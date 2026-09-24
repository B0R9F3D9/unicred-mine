use std::io::{self, BufRead, Write};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_LINE_BYTES: usize = 16 * 1024;
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);

pub(crate) struct MessageReader<R> {
    inner: R,
    pending: Vec<u8>,
    started: Option<Instant>,
}

impl<R: BufRead> MessageReader<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            pending: Vec::new(),
            started: None,
        }
    }

    pub(crate) fn read(&mut self) -> io::Result<Option<Msg>> {
        loop {
            if self.started.is_some_and(|start| start.elapsed() >= FRAME_TIMEOUT) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "message frame timed out"));
            }
            let bytes = self.inner.fill_buf()?;
            if bytes.is_empty() {
                return if self.pending.is_empty() {
                    Ok(None)
                } else {
                    Err(io::Error::new(io::ErrorKind::UnexpectedEof, "unterminated message"))
                };
            }
            let end = bytes.iter().position(|&b| b == b'\n');
            let count = end.map_or(bytes.len(), |i| i + 1);
            if self.pending.len() + count > MAX_LINE_BYTES {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "message exceeds line limit"));
            }
            self.started.get_or_insert_with(Instant::now);
            self.pending.extend_from_slice(&bytes[..count]);
            self.inner.consume(count);
            if end.is_some() {
                let msg = serde_json::from_slice(&self.pending)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                self.pending.clear();
                self.started = None;
                return Ok(Some(msg));
            }
        }
    }
}

pub(crate) fn send(writer: &mut impl Write, msg: &Msg) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(msg)?;
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "message exceeds line limit"));
    }
    writer.write_all(&bytes)?;
    writer.flush()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Msg {
    Hello {
        protocol: u32,
    },
    Ready {
        name: String,
        device: String,
        backend: String,
    },
    Job {
        id: u64,
        miner: String,
        domain: String,
        contract: String,
        chain_id: u64,
        challenge: String,
        anchor_block: u64,
        target: String,
        target_hi: u32,
        target_lo: u32,
        nonce_high: String,
        hi_word: u32,
        base: u32,
        count: u32,
    },
    Abort {
        id: u64,
    },
    Progress {
        id: u64,
        hashes: u64,
        mhps: f64,
        best_depth: u32,
    },
    Hit {
        id: u64,
        nonce: String,
        hash: String,
        hi_word: u32,
        ctr: u32,
    },
    Done {
        id: u64,
        hashes: u64,
    },
    Ping,
    Pong,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_framing_roundtrip() {
        let msg = Msg::Job {
            id: 42,
            miner: "0x1111111111111111111111111111111111111111".into(),
            domain: "0xd38d03374ffe0ab0595a37e26339a924c9bf9d87e54292dabb07b3bddb3cc04e".into(),
            contract: "0xf60de24f228dc7ca6ff025958d2ee3a956ed88e5".into(),
            chain_id: 130,
            challenge: "0x0000000000000000000000000000000000000000000000000000000000000000".into(),
            anchor_block: 59400000,
            target: "0x0000000000010000000000000000000000000000000000000000000000000000".into(),
            target_hi: 0x00000000,
            target_lo: 0x00010000,
            nonce_high: "0x1234567890abcdef1234567890abcdef1234567890abcdef".into(),
            hi_word: 1,
            base: 0,
            count: 1000000,
        };

        let mut buf = Vec::new();
        send(&mut buf, &msg).unwrap();

        let mut reader = MessageReader::new(Cursor::new(buf));
        let decoded = reader.read().unwrap().unwrap();

        if let Msg::Job { id, count, .. } = decoded {
            assert_eq!(id, 42);
            assert_eq!(count, 1000000);
        } else {
            panic!("Decoded wrong message variant");
        }
    }
}
