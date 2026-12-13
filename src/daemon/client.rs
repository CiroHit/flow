use std::time::Duration;

use serde_json::Value;

use crate::daemon::{CreateRunRequest, CreateRunResponse, RunDetailResponse};
use crate::error::FlowError;
use crate::store::RunRecord;

pub struct DaemonClient {
    pub base_url: String,
    client: reqwest::Client,
}

impl DaemonClient {
    pub fn new(bind_addr: &str) -> Result<Self, FlowError> {
        let base_url = if bind_addr.starts_with("http://") || bind_addr.starts_with("https://") {
            bind_addr.trim_end_matches('/').to_string()
        } else {
            format!("http://{}", bind_addr.trim_end_matches('/'))
        };
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| FlowError::Runner(format!("daemon client init: {e}")))?;
        Ok(Self { base_url, client })
    }

    pub async fn is_healthy(&self) -> bool {
        self.client
            .get(format!("{}/health", self.base_url))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }

    pub async fn create_run(&self, req: &CreateRunRequest) -> Result<CreateRunResponse, FlowError> {
        let res = self
            .client
            .post(format!("{}/runs", self.base_url))
            .json(req)
            .send()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon create_run: {e}")))?;
        if !res.status().is_success() {
            return Err(FlowError::Runner(format!(
                "daemon create_run HTTP {}",
                res.status()
            )));
        }
        res.json::<CreateRunResponse>()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon parse response: {e}")))
    }

    pub async fn list_runs(&self) -> Result<Vec<RunRecord>, FlowError> {
        let res = self
            .client
            .get(format!("{}/runs", self.base_url))
            .send()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon list_runs: {e}")))?;
        res.json::<Vec<RunRecord>>()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon parse runs: {e}")))
    }

    pub async fn get_run(&self, id: &str) -> Result<RunDetailResponse, FlowError> {
        let res = self
            .client
            .get(format!("{}/runs/{id}", self.base_url))
            .send()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon get_run: {e}")))?;
        if !res.status().is_success() {
            return Err(FlowError::Usage(format!("run '{id}' not found")));
        }
        res.json::<RunDetailResponse>()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon parse run: {e}")))
    }

    pub async fn approve(&self, id: &str) -> Result<Value, FlowError> {
        let res = self
            .client
            .post(format!("{}/runs/{id}/approve", self.base_url))
            .send()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon approve: {e}")))?;
        if !res.status().is_success() {
            return Err(FlowError::Usage(format!(
                "approve failed (HTTP {})",
                res.status()
            )));
        }
        res.json::<Value>()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon parse approve: {e}")))
    }

    pub async fn cancel(&self, id: &str) -> Result<Value, FlowError> {
        let res = self
            .client
            .post(format!("{}/runs/{id}/cancel", self.base_url))
            .send()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon cancel: {e}")))?;
        res.json::<Value>()
            .await
            .map_err(|e| FlowError::Runner(format!("daemon parse cancel: {e}")))
    }

    pub async fn stream_events_live(&self, id: &str) -> Result<(), FlowError> {
        use std::io::{self, Write};
        let stream_client = reqwest::Client::new();
        let mut resp = stream_client
            .get(format!("{}/runs/{id}/events", self.base_url))
            .send()
            .await
            .map_err(|e| FlowError::Runner(format!("attach SSE: {e}")))?;
        if !resp.status().is_success() {
            return Err(FlowError::Runner(format!(
                "attach SSE HTTP {}",
                resp.status()
            )));
        }

        let mut buf = String::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| FlowError::Runner(format!("attach chunk: {e}")))?
        {
            buf.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim_end_matches('\r').to_string();
                buf.drain(..=pos);
                if line.starts_with("event:") || line.starts_with("data:") {
                    println!("{line}");
                    let _ = io::stdout().flush();
                }
            }
        }
        if !buf.trim().is_empty() {
            println!("{}", buf.trim());
            let _ = io::stdout().flush();
        }
        Ok(())
    }
}
