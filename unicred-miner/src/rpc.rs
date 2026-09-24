use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde_json::{json, Value};

const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36";

#[derive(Clone)]
pub struct Rpc {
    http: Client,
    urls: Vec<String>,
}

impl Rpc {
    pub fn new(urls: Vec<String>) -> Result<Self> {
        let http = Client::builder()
            .user_agent(UA)
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        Ok(Self { http, urls })
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut last = None;
        for url in &self.urls {
            match self.post(url, &body) {
                Ok(v) => return Ok(v),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| anyhow::anyhow!("no rpc urls")))
    }

    pub fn batch(&self, reqs: &[Value]) -> Result<Vec<Value>> {
        const CHUNK: usize = 4;
        if reqs.len() <= CHUNK {
            return self.batch_once(reqs);
        }
        let mut out = Vec::with_capacity(reqs.len());
        for chunk in reqs.chunks(CHUNK) {
            out.extend(self.batch_once(chunk)?);
        }
        out.sort_by_key(|v| v.get("id").and_then(|i| i.as_u64()).unwrap_or(0));
        Ok(out)
    }

    fn batch_once(&self, reqs: &[Value]) -> Result<Vec<Value>> {
        let body = Value::Array(reqs.to_vec());
        let mut last = None;
        for url in &self.urls {
            match self.post_raw(url, &body) {
                Ok(Value::Array(items)) => return Ok(items),
                Ok(other) => last = Some(anyhow::anyhow!("expected batch array, got {}", other)),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| anyhow::anyhow!("no rpc urls")))
    }

    fn post(&self, url: &str, body: &Value) -> Result<Value> {
        let raw = self.post_raw(url, body)?;
        if let Some(err) = raw.get("error") {
            anyhow::bail!("rpc error: {}", err);
        }
        raw.get("result").cloned().context("missing result")
    }

    fn post_raw(&self, url: &str, body: &Value) -> Result<Value> {
        let resp = self
            .http
            .post(url)
            .header("content-type", "application/json")
            .json(body)
            .send()
            .with_context(|| format!("post {}", url))?;
        let status = resp.status();
        let text = resp.text()?;
        anyhow::ensure!(status.is_success(), "{} HTTP {}: {}", url, status, trunc(&text));
        serde_json::from_str(&text).with_context(|| format!("json from {}: {}", url, trunc(&text)))
    }
}

fn trunc(s: &str) -> String {
    const N: usize = 240;
    if s.len() <= N { s.to_string() } else { format!("{}...", &s[..N]) }
}
