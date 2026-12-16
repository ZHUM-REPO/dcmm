//! HTTP access: one shared client, friendly errors, a small response cache.

use crate::error::{CmdError, CmdResult};
use dcmm_core::gamebanana::https_host;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!(
    "DCMM/",
    env!("CARGO_PKG_VERSION"),
    " (Deadlock Custom Mod Manager; desktop app)"
);
/// JSON responses larger than this are refused.
const MAX_JSON_BYTES: usize = 24 * 1024 * 1024;
const CACHE_ENTRIES: usize = 120;

/// The only hosts DCMM ever talks to (redirects elsewhere are refused).
pub fn is_allowed_host(url: &str) -> bool {
    https_host(url).is_some_and(|host| {
        ["gamebanana.com", "deadlock-api.com"]
            .iter()
            .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
    })
}

pub struct Http {
    client: reqwest::Client,
    cache: Mutex<HashMap<String, (Instant, Arc<Value>)>>,
}

impl Http {
    pub fn new() -> Result<Self, reqwest::Error> {
        let redirects = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 8 {
                attempt.error("too many redirects")
            } else if is_allowed_host(attempt.url().as_str()) {
                attempt.follow()
            } else {
                let target = attempt.url().to_string();
                attempt.error(format!("refusing redirect to {target}"))
            }
        });
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(45))
            .redirect(redirects)
            .build()?;
        Ok(Http {
            client,
            cache: Mutex::new(HashMap::new()),
        })
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    fn cached(&self, url: &str, ttl: Duration) -> Option<Arc<Value>> {
        let cache = self.cache.lock().ok()?;
        let (stored, value) = cache.get(url)?;
        (stored.elapsed() < ttl).then(|| value.clone())
    }

    fn store(&self, url: &str, value: Arc<Value>) {
        if let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= CACHE_ENTRIES {
                // Drop the oldest half; simple and good enough for a UI cache.
                let mut ages: Vec<(Instant, String)> =
                    cache.iter().map(|(k, (t, _))| (*t, k.clone())).collect();
                ages.sort();
                for (_, key) in ages.into_iter().take(CACHE_ENTRIES / 2) {
                    cache.remove(&key);
                }
            }
            cache.insert(url.to_string(), (Instant::now(), value));
        }
    }

    /// GETs a JSON document. Responses are cached for `ttl`; transient
    /// failures are retried once.
    pub async fn json(&self, url: &str, ttl: Duration) -> CmdResult<Arc<Value>> {
        if !is_allowed_host(url) {
            return Err(CmdError::new("network", format!("blocked request to {url}")));
        }
        if let Some(hit) = self.cached(url, ttl) {
            log::debug!("GET {url} (cached)");
            return Ok(hit);
        }
        let started = Instant::now();
        let mut last_error = None;
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
            match self.fetch_json(url).await {
                Ok(value) => {
                    log::debug!("GET {url} ok in {} ms", started.elapsed().as_millis());
                    let value = Arc::new(value);
                    self.store(url, value.clone());
                    return Ok(value);
                }
                Err((retry, error)) => {
                    log::warn!("GET {url} failed (attempt {}): {}", attempt + 1, error.message);
                    last_error = Some(error);
                    if !retry {
                        break;
                    }
                }
            }
        }
        Err(last_error.unwrap_or_else(|| CmdError::new("network", "request failed")))
    }

    /// Returns `(retryable, error)` on failure.
    async fn fetch_json(&self, url: &str) -> Result<Value, (bool, CmdError)> {
        let response = self
            .client
            .get(url)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| (e.is_timeout() || e.is_connect(), describe(&e, url)))?;
        let status = response.status();
        if !status.is_success() {
            let retry = status.is_server_error() || status.as_u16() == 429;
            let host = https_host(url).unwrap_or_default();
            let message = match status.as_u16() {
                429 => format!("{host} is rate limiting requests. Wait a moment and try again."),
                404 => format!("{host} could not find that item (HTTP 404)."),
                code => format!("{host} answered with HTTP {code}."),
            };
            return Err((retry, CmdError::new("network", message)));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| (true, describe(&e, url)))?;
        if bytes.len() > MAX_JSON_BYTES {
            return Err((
                false,
                CmdError::new("network", "the server sent an unexpectedly large response"),
            ));
        }
        serde_json::from_slice(&bytes).map_err(|e| {
            (
                false,
                CmdError::new(
                    "network",
                    format!("the server sent a response that could not be read ({e})"),
                ),
            )
        })
    }
}

/// Turns a transport error into something a person can act on.
pub fn describe(error: &reqwest::Error, url: &str) -> CmdError {
    let host = https_host(url).unwrap_or_else(|| "the server".into());
    let message = if error.is_timeout() {
        format!("{host} took too long to answer. Check your connection and try again.")
    } else if error.is_connect() {
        format!("Could not connect to {host}. Check your internet connection.")
    } else if error.is_redirect() {
        format!("{host} redirected to a location that is not allowed.")
    } else {
        format!("Request to {host} failed: {error}")
    };
    CmdError::new("network", message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_hosts_are_allowed() {
        assert!(is_allowed_host("https://gamebanana.com/apiv11/Mod/Index"));
        assert!(is_allowed_host("https://files.gamebanana.com/mods/a.zip"));
        assert!(is_allowed_host("https://api.deadlock-api.com/v1/patches"));
        assert!(!is_allowed_host("http://gamebanana.com/"));
        assert!(!is_allowed_host("https://gamebanana.com.evil.test/"));
        assert!(!is_allowed_host("https://example.com/"));
        assert!(!is_allowed_host("file:///etc/passwd"));
    }
}
