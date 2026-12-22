use hmac::{Hmac, Mac};
use reqwest::StatusCode;
use serde_json::{json, Value};
use sha2::Sha256;
use std::time::Duration;

pub const BASE_URL: &str = "https://api.infrai.cc";

#[derive(Debug)]
pub enum InfraiError {
    Transport(String),
    Decode(String),
    Api { code: String, detail: Value, status: u16 },
}

impl std::fmt::Display for InfraiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(s) => write!(f, "transport: {s}"),
            Self::Decode(s) => write!(f, "decode: {s}"),
            Self::Api { code, status, .. } => write!(f, "Infrai {code} (HTTP {status})"),
        }
    }
}

impl std::error::Error for InfraiError {}

#[derive(Clone)]
pub struct InfraiClient {
    http: reqwest::Client,
    key: String,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, InfraiError> {
        let key = std::env::var("INFRAI_API_KEY")
            .map_err(|_| InfraiError::Transport("set INFRAI_API_KEY".into()))?;
        Ok(Self { http: reqwest::Client::new(), key })
    }

    pub async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, InfraiError> {
        for attempt in 0..4u64 {
            let mut request = self.http.request(method.clone(), format!("{BASE_URL}{path}"))
                .header("Authorization", format!("Bearer {}", self.key));
            if let Some(payload) = body.clone() { request = request.json(&payload); }
            let response = request.send().await.map_err(|e| InfraiError::Transport(e.to_string()))?;
            let status = response.status();
            let retry_after = response.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
            let envelope: Value = response.json().await.map_err(|e| InfraiError::Decode(e.to_string()))?;
            if envelope.get("ok").and_then(Value::as_bool) != Some(true) {
                let error = envelope.get("error").cloned().unwrap_or(Value::Null);
                let code = error.get("code").and_then(Value::as_str).unwrap_or("API_ERROR").to_string();
                if status == StatusCode::TOO_MANY_REQUESTS && attempt < 3 {
                    tokio::time::sleep(Duration::from_secs(retry_after.unwrap_or(2u64.pow(attempt as u32)))).await;
                    continue;
                }
                return Err(InfraiError::Api { code, detail: error, status: status.as_u16() });
            }
            return Ok(envelope.get("data").cloned().unwrap_or(Value::Null));
        }
        unreachable!()
    }

    pub async fn report_metric(&self, name: &str, kind: &str, value: f64, tags: Value) -> Result<Value, InfraiError> {
        self.call(reqwest::Method::POST, "/v1/metrics/report", Some(json!({"type": kind, "name": name, "value": value, "tags": tags}))).await
    }

    pub async fn usage_timeseries(&self) -> Result<Value, InfraiError> {
        self.call(reqwest::Method::GET, "/v1/account/usage/timeseries", None).await
    }

    pub async fn create_temp_key(&self, name: &str) -> Result<Value, InfraiError> {
        self.call(reqwest::Method::POST, "/v1/account/keys/create", Some(json!({"name": name, "idempotency_key": format!("{name}-once")}))).await
    }

    pub async fn rotate_temp_key(&self, id: &str) -> Result<Value, InfraiError> {
        self.call(reqwest::Method::POST, &format!("/v1/account/keys/rotate/{id}"), Some(json!({"grace_hours": 1, "idempotency_key": format!("rotate-{id}")}))).await
    }

    pub async fn revoke_temp_key(&self, id: &str) -> Result<Value, InfraiError> {
        self.call(reqwest::Method::DELETE, &format!("/v1/account/keys/revoke/{id}"), None).await
    }

    pub fn verify_webhook(secret: &str, payload: &[u8], signature_hex: &str) -> bool {
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
        mac.update(payload);
        let expected = mac.finalize().into_bytes();
        let supplied = (0..expected.len()).filter_map(|i| u8::from_str_radix(&signature_hex[i * 2..i * 2 + 2], 16).ok()).collect::<Vec<_>>();
        supplied.as_slice() == expected.as_slice()
    }
}

#[derive(Debug, PartialEq)]
pub struct ReportPlan { pub receipts: u32, pub reminders: u32, pub campaign_total: u32 }

pub fn plan_reports(receipts: u32, volunteers_due: u32, campaign_events: u32) -> ReportPlan {
    ReportPlan { receipts, reminders: volunteers_due, campaign_total: receipts + campaign_events }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_total_combines_receipts_and_campaign_events() {
        assert_eq!(plan_reports(12, 4, 7), ReportPlan { receipts: 12, reminders: 4, campaign_total: 19 });
    }

    #[test]
    fn webhook_signature_is_checked_before_processing() {
        let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
        mac.update(b"receipt:12");
        let sig = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert!(InfraiClient::verify_webhook("secret", b"receipt:12", &sig));
    }
}
