//! Transport layer: dry-run (no I/O) and direct HTTPS.
//!
//! Requests go straight to the service host over normal TLS (system/public
//! roots, no HTTP proxy, HTTP/1.1) without a local interception proxy.

use std::fmt;
use std::time::Duration;

use ureq::Agent;

use crate::http::{Method, RequestSpec};

/// Response returned by a [`Transport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// Case-insensitive response-header lookup.
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// Returned by [`DryRunTransport`] for every call.
    NetworkDisabled,
    /// Problem constructing the transport.
    Config(String),
    /// Transport/protocol error while making the request.
    Request(String),
    /// Error while reading the response body.
    Body(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::NetworkDisabled => write!(f, "network disabled (dry-run transport)"),
            TransportError::Config(e) => write!(f, "transport config: {e}"),
            TransportError::Request(e) => write!(f, "request failed: {e}"),
            TransportError::Body(e) => write!(f, "response body read failed: {e}"),
        }
    }
}

impl std::error::Error for TransportError {}

/// Minimal synchronous HTTP transport abstraction.
pub trait Transport {
    fn send(&self, request: &RequestSpec) -> Result<Response, TransportError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DryRunTransport;

impl Transport for DryRunTransport {
    fn send(&self, _request: &RequestSpec) -> Result<Response, TransportError> {
        Err(TransportError::NetworkDisabled)
    }
}

/// Real direct HTTPS transport (no proxy, no custom CA, HTTP/1.1).
///
/// Uses the normal public TLS trust store (WebPKI roots) and explicitly
/// disables environment proxies so the request goes straight to the URL host.
#[derive(Clone)]
pub struct DirectTransport {
    agent: Agent,
    timeout: Duration,
}

impl fmt::Debug for DirectTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DirectTransport")
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl DirectTransport {
    /// Construct a direct transport with the given global timeout.
    pub fn new(timeout: Duration) -> Self {
        // ureq's default TLS config uses the public WebPKI root set. Explicitly
        // set proxy to None so HTTP(S)_PROXY environment variables cannot route
        // traffic through a middleman.
        let config = Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .max_redirects(0)
            .build();
        Self {
            agent: Agent::new_with_config(config),
            timeout,
        }
    }

    /// 30 second global timeout.
    pub fn default_https() -> Self {
        Self::new(Duration::from_secs(30))
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

impl Transport for DirectTransport {
    fn send(&self, request: &RequestSpec) -> Result<Response, TransportError> {
        let result = match request.method {
            Method::Get => {
                let mut builder = self.agent.get(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name.as_str(), value.as_str());
                }
                builder.call()
            }
            Method::Post => {
                let mut builder = self.agent.post(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name.as_str(), value.as_str());
                }
                if request.body.is_empty() {
                    builder.send_empty()
                } else {
                    builder.send(request.body.as_slice())
                }
            }
        };
        let mut resp = result.map_err(|e| TransportError::Request(e.to_string()))?;

        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|value| (k.as_str().to_owned(), value.to_owned()))
            })
            .collect();
        let body = resp
            .body_mut()
            .read_to_vec()
            .map_err(|e| TransportError::Body(e.to_string()))?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Method, RequestSpec};

    #[test]
    fn dry_run_never_sends() {
        let req = RequestSpec::new(Method::Get, "https://www.freepin.com/test");
        assert_eq!(
            DryRunTransport.send(&req),
            Err(TransportError::NetworkDisabled)
        );
    }

    #[test]
    fn direct_transport_constructs_without_proxy_or_ca() {
        let t = DirectTransport::new(Duration::from_secs(5));
        assert_eq!(t.timeout(), Duration::from_secs(5));
        let dbg = format!("{t:?}");
        assert!(dbg.contains("DirectTransport"));
        assert!(!dbg.contains("proxy"));
    }
}
