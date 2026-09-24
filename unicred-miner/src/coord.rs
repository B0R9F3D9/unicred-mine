#![allow(dead_code)]
use std::collections::{hash_map::RandomState, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::io::BufReader;
use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use alloy_primitives::{Address, B256, U256};
use alloy_signer_local::PrivateKeySigner;
use anyhow::{Context, Result};

use crate::api::{RoundInfo, Unicred};
use crate::codec;
use crate::config::TOTAL_SUPPLY;
use crate::protocol::{self, MessageReader, Msg, PROTOCOL_VERSION};
use crate::submit;
use crate::work;

const MAX_CONNECTIONS: usize = 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(180);
const ROUND_POLL_INTERVAL: Duration = Duration::from_millis(1000);
const STATS_INTERVAL: Duration = Duration::from_secs(5);

type Shared = Arc<Mutex<State>>;

struct Worker {
    name: String,
    device: String,
    backend: String,
    mhps: f64,
    inflight: Option<Lease>,
    last: Instant,
}

#[derive(Clone)]
struct Lease {
    id: u64,
    epoch: u64,
    round: RoundInfo,
    nonce_high: [u8; 24],
    hi_word: u32,
    base: u32,
    count: u32,
    started: Instant,
}

struct NonceSpace {
    nonce_high: [u8; 24],
    next_hi_word: u32,
}

impl NonceSpace {
    fn new() -> Self {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        let seed = hasher.finish();

        let mut nonce_high = [0u8; 24];
        let rand_bytes = seed.to_le_bytes();
        nonce_high[0..8].copy_from_slice(&rand_bytes);
        nonce_high[8..16].copy_from_slice(&rand_bytes);
        nonce_high[16..24].copy_from_slice(&rand_bytes);

        Self {
            nonce_high,
            next_hi_word: (seed >> 16) as u32,
        }
    }

    fn allocate(&mut self) -> ([u8; 24], u32, u32) {
        let hi_word = self.next_hi_word;
        self.next_hi_word = self.next_hi_word.wrapping_add(1);
        (self.nonce_high, hi_word, 0)
    }
}

struct State {
    miner: Address,
    round: Option<RoundInfo>,
    epoch: u64,
    refreshed: Option<Instant>,
    workers: HashMap<u64, Worker>,
    connections: usize,
    next_connection: u64,
    next_job: u64,
    nonces: NonceSpace,
    job_ms: f64,
    total_hashes: u64,
    minted_done: bool,
}

impl State {
    fn new(miner: Address, job_ms: f64) -> Self {
        Self {
            miner,
            round: None,
            epoch: 0,
            refreshed: None,
            workers: HashMap::new(),
            connections: 0,
            next_connection: 1,
            next_job: 1,
            nonces: NonceSpace::new(),
            job_ms,
            total_hashes: 0,
            minted_done: false,
        }
    }

    fn update_round(&mut self, round: RoundInfo) -> bool {
        let new_work = self
            .round
            .as_ref()
            .map_or(true, |old| old.prev_work != round.prev_work || old.anchor_hash != round.anchor_hash);

        let changed = self.round.as_ref() != Some(&round);
        if new_work {
            self.epoch = self.epoch.wrapping_add(1);
        }
        self.round = Some(round);
        self.refreshed = Some(Instant::now());
        changed
    }

    fn ready(&mut self, id: u64, name: String, device: String, backend: String) -> Result<()> {
        self.workers.insert(
            id,
            Worker {
                name,
                device,
                backend,
                mhps: 0.0,
                inflight: None,
                last: Instant::now(),
            },
        );
        Ok(())
    }

    fn issue(&mut self, id: u64) -> Result<Option<Msg>> {
        if self.minted_done {
            return Ok(None);
        }
        let worker = self.workers.get(&id).context("worker not registered")?;
        if worker.inflight.is_some() {
            return Ok(None);
        }
        let round = match self.round.clone() {
            Some(r) => r,
            None => return Ok(None),
        };

        let count = job_count(worker.mhps, self.job_ms);
        let job_id = self.next_job;
        self.next_job = self.next_job.wrapping_add(1);

        let (nonce_high, hi_word, base) = self.nonces.allocate();
        self.workers.get_mut(&id).unwrap().inflight = Some(Lease {
            id: job_id,
            epoch: self.epoch,
            round: round.clone(),
            nonce_high,
            hi_word,
            base,
            count,
            started: Instant::now(),
        });

        let target_bytes = round.your_target.to_be_bytes::<32>();
        let target_hi = u32::from_be_bytes(target_bytes[0..4].try_into().unwrap());
        let target_lo = u32::from_be_bytes(target_bytes[4..8].try_into().unwrap());

        Ok(Some(Msg::Job {
            id: job_id,
            miner: format!("{:#x}", self.miner),
            domain: format!("{:#x}", crate::config::DOMAIN),
            contract: format!("{:#x}", crate::config::COLLECTION),
            chain_id: crate::config::CHAIN_ID,
            challenge: format!("{:#x}", round.challenge),
            anchor_block: round.anchor_block.to::<u64>(),
            target: format!("0x{:064x}", round.your_target),
            target_hi,
            target_lo,
            nonce_high: format!("0x{}", hex::encode(nonce_high)),
            hi_word,
            base,
            count,
        }))
    }

    fn report_progress(&mut self, peer: u64, _id: u64, hashes: u64, mhps: f64) {
        if let Some(worker) = self.workers.get_mut(&peer) {
            worker.mhps = mhps;
            worker.last = Instant::now();
        }
        self.total_hashes += hashes;
    }

    fn finish_job(&mut self, peer: u64, id: u64) {
        if let Some(worker) = self.workers.get_mut(&peer) {
            if worker.inflight.as_ref().map_or(false, |l| l.id == id) {
                worker.inflight = None;
            }
        }
    }
}

fn job_count(mhps: f64, job_ms: f64) -> u32 {
    let raw = (mhps * 1_000_000.0 * (job_ms / 1000.0)) as u64;
    let aligned = ((raw / 65536).max(1) * 65536).min(100_000_000);
    aligned as u32
}

pub fn run_coordinator(
    unicred: Unicred,
    miner: Address,
    bind_addr: &str,
    signer: Option<PrivateKeySigner>,
    job_ms: f64,
) -> Result<()> {
    let state = Arc::new(Mutex::new(State::new(miner, job_ms)));
    let (tx_events, rx_events) = mpsc::channel();

    eprintln!("[coord] Binding to TCP {bind_addr}...");
    let listener = TcpListener::bind(bind_addr)
        .with_context(|| format!("failed to bind coordinator to {bind_addr}"))?;

    // Thread 1: Polling Unichain state
    let state_poll = state.clone();
    let unicred_poll = unicred.clone();
    let tx_poll = tx_events.clone();
    thread::spawn(move || loop {
        match unicred_poll.current_round(miner) {
            Ok(round) => {
                let mut st = state_poll.lock().unwrap();
                if st.minted_done {
                    break;
                }
                if round.minted >= U256::from(TOTAL_SUPPLY) {
                    eprintln!("[coord] All 4,444 unicorns have been minted! Stopping.");
                    st.minted_done = true;
                    break;
                }
                let changed = st.update_round(round.clone());
                if changed {
                    let diff_bits = 256.0 - (round.your_target.approx_log2() as f64);
                    eprintln!(
                        "[coord] Round #{}: Block {} | Price: {} ETH | Diff: {:.1} bits | PrevWork: {:#x}",
                        round.minted,
                        round.block_number,
                        format_eth(round.price),
                        diff_bits,
                        round.prev_work
                    );
                    let _ = tx_poll.send(CoordEvent::RoundChanged);
                }
            }
            Err(e) => {
                eprintln!("[coord] Warning: RPC error: {e}");
            }
        }
        thread::sleep(ROUND_POLL_INTERVAL);
    });

    // Thread 2: Periodic Stats reporter
    let state_stats = state.clone();
    thread::spawn(move || loop {
        thread::sleep(STATS_INTERVAL);
        let st = state_stats.lock().unwrap();
        if st.minted_done {
            break;
        }
        let total_mhps: f64 = st.workers.values().map(|w| w.mhps).sum();
        let active = st.workers.len();
        if active > 0 {
            eprintln!(
                "[coord] Cluster stats: {} active workers | {:.2} MH/s total | Total hashes: {}",
                active, total_mhps, st.total_hashes
            );
        }
    });

    // Thread 3: Accept incoming worker TCP connections
    let state_accept = state.clone();
    let tx_accept = tx_events.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[coord] Error accepting stream: {e}");
                    continue;
                }
            };
            let state_worker = state_accept.clone();
            let tx_worker = tx_accept.clone();

            thread::spawn(move || {
                if let Err(e) = handle_worker(stream, state_worker, tx_worker) {
                    // Normal disconnects are common, print cleanly
                    eprintln!("[coord] Worker session ended: {e}");
                }
            });
        }
    });

    // Main thread: Event loop handling hits and round changes
    while let Ok(event) = rx_events.recv() {
        match event {
            CoordEvent::Hit {
                peer_id,
                job_id: _,
                nonce,
                hash,
            } => {
                eprintln!("\n****************************************************************");
                eprintln!("[coord] 🦄 HIT RECEIVED from worker {peer_id}!");
                eprintln!("[coord] Nonce : {nonce:#x}");
                eprintln!("[coord] Hash  : {hash:#x}");
                eprintln!("****************************************************************\n");

                let (anchor_block, price) = {
                    let st = state.lock().unwrap();
                    let round = match st.round.as_ref() {
                        Some(r) => r.clone(),
                        None => {
                            eprintln!("[coord] Error: No active round!");
                            continue;
                        }
                    };
                    // Verify solution locally
                    if !work::meets_target(&hash.0, round.your_target) {
                        eprintln!("[coord] Rejecting hit: hash does not meet target!");
                        continue;
                    }
                    (round.anchor_block, round.price)
                };

                // Submit transaction if signer is configured
                if let Some(ref s) = signer {
                    eprintln!("[coord] Submitting mint transaction to Unichain...");
                    match submit::send_mine(&unicred, s, anchor_block, nonce, price) {
                        Ok(tx_hash) => {
                            eprintln!("[coord] MINT CONFIRMED IN TX: {tx_hash:#x}");
                            eprintln!("[coord] Stopping cluster after mint as configured. Exiting.");
                            state.lock().unwrap().minted_done = true;
                            std::process::exit(0);
                        }
                        Err(e) => {
                            eprintln!("[coord] Failed to broadcast/confirm mine tx: {e}");
                        }
                    }
                } else {
                    eprintln!("[coord] [DRY RUN] No private key provided. Mint transaction was NOT sent.");
                    eprintln!("[coord] Set UNICRED_KEY in .env or pass --key to automatically submit.");
                    eprintln!("[coord] Stopping cluster as configured.");
                    state.lock().unwrap().minted_done = true;
                    std::process::exit(0);
                }
            }
            CoordEvent::RoundChanged => {
                // Round changed, workers will be updated on next issue/heartbeat
            }
        }
    }

    Ok(())
}

enum CoordEvent {
    RoundChanged,
    Hit {
        peer_id: u64,
        job_id: u64,
        nonce: U256,
        hash: B256,
    },
}

fn handle_worker(
    mut stream: TcpStream,
    state: Shared,
    tx_events: mpsc::Sender<CoordEvent>,
) -> Result<()> {
    stream.set_read_timeout(Some(CONNECTION_TIMEOUT))?;
    stream.set_write_timeout(Some(CONNECTION_TIMEOUT))?;

    let peer_addr = stream.peer_addr()?;
    let mut reader = MessageReader::new(BufReader::new(stream.try_clone()?));

    // Send Hello
    protocol::send(&mut stream, &Msg::Hello { protocol: PROTOCOL_VERSION })?;

    // Wait for Ready
    let ready_msg = reader.read()?.context("worker closed connection before ready")?;
    let (name, device, backend) = match ready_msg {
        Msg::Ready { name, device, backend } => (name, device, backend),
        other => anyhow::bail!("expected Ready message, got {:?}", other),
    };

    let peer_id = {
        let mut st = state.lock().unwrap();
        let id = st.next_connection;
        st.next_connection += 1;
        st.ready(id, name.clone(), device.clone(), backend.clone())?;
        eprintln!("[coord] Worker #{id} connected: '{name}' on {device} ({backend}) from {peer_addr}");
        id
    };

    loop {
        // Check if job needs to be issued
        let job_to_send = {
            let mut st = state.lock().unwrap();
            if st.minted_done {
                break;
            }
            st.issue(peer_id)?
        };

        if let Some(job) = job_to_send {
            protocol::send(&mut stream, &job)?;
        }

        // Read incoming messages from worker
        match reader.read()? {
            Some(Msg::Progress { id, hashes, mhps, best_depth: _ }) => {
                let mut st = state.lock().unwrap();
                st.report_progress(peer_id, id, hashes, mhps);
            }
            Some(Msg::Hit { id, nonce, hash, .. }) => {
                let nonce_u256 = U256::from_str_radix(nonce.trim_start_matches("0x"), 16)?;
                let hash_bytes = codec::from_hex(&hash)?;
                let hash_b256 = B256::from_slice(&hash_bytes);

                let _ = tx_events.send(CoordEvent::Hit {
                    peer_id,
                    job_id: id,
                    nonce: nonce_u256,
                    hash: hash_b256,
                });
            }
            Some(Msg::Done { id, hashes }) => {
                let mut st = state.lock().unwrap();
                st.total_hashes += hashes;
                st.finish_job(peer_id, id);
            }
            Some(Msg::Pong) => {}
            Some(Msg::Ping) => {
                protocol::send(&mut stream, &Msg::Pong)?;
            }
            None => {
                // Connection closed
                break;
            }
            _ => {}
        }

        thread::sleep(Duration::from_millis(50));
    }

    {
        let mut st = state.lock().unwrap();
        st.workers.remove(&peer_id);
    }
    eprintln!("[coord] Worker #{peer_id} ('{name}') disconnected.");
    Ok(())
}

fn format_eth(wei: U256) -> String {
    let s = wei.to_string();
    if s.len() <= 18 {
        let dec = format!("{:0>18}", s);
        format!("0.{}", &dec[..4])
    } else {
        let whole = &s[..s.len() - 18];
        let frac = &s[s.len() - 18..s.len() - 14];
        format!("{}.{}", whole, frac)
    }
}
