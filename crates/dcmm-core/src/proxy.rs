//! How DCMM reaches the internet: the way Windows is set up, directly, or
//! through a proxy of the player's own. No network access here.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::net::Ipv6Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    /// The proxy set in Windows, if any.
    #[default]
    System,
    /// No proxy, even if Windows has one.
    Direct,
    /// The one described here.
    Own,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProxyKind {
    #[default]
    Http,
    Https,
    Socks5,
}

/// The proxy settings. The password is not among them: it is kept in a file
/// of its own (`AppPaths::secrets_file`) that nothing else reads or exports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Proxy {
    pub mode: ProxyMode,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    /// Empty: the proxy wants no name and password.
    pub user: String,
    /// Hosts that are reached without the proxy, separated by commas.
    pub bypass: String,
}

/// A host name or address as it can stand in a URL.
fn is_host(host: &str) -> bool {
    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return inner.parse::<Ipv6Addr>().is_ok();
    }
    !host.is_empty()
        && host.len() <= 253
        && host
            .split('.')
            .all(|label| !label.is_empty() && label.len() <= 63 && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') && !label.starts_with('-') && !label.ends_with('-'))
}

impl Proxy {
    /// Tidies what was typed: spaces, a pasted `http://` in front of the host
    /// and a port behind it.
    pub fn sanitized(mut self) -> Self {
        let mut host = self.host.trim().trim_end_matches('/').to_string();
        for (prefix, kind) in [
            ("http://", ProxyKind::Http),
            ("https://", ProxyKind::Https),
            ("socks5h://", ProxyKind::Socks5),
            ("socks5://", ProxyKind::Socks5),
        ] {
            if let Some(rest) = host.to_ascii_lowercase().strip_prefix(prefix) {
                host = host[host.len() - rest.len()..].to_string();
                self.kind = kind;
            }
        }
        // A bare IPv6 address has more than one colon and keeps them.
        if host.matches(':').count() == 1 || host.contains("]:") {
            if let Some((name, port)) = host.rsplit_once(':') {
                if let Ok(port) = port.parse::<u16>() {
                    self.port = port;
                    host = name.to_string();
                }
            }
        }
        if host.parse::<Ipv6Addr>().is_ok() {
            host = format!("[{host}]");
        }
        self.host = host;
        self.user = self.user.trim().chars().take(200).collect();
        self.bypass = self.bypass_hosts().join(", ");
        self
    }

    /// Whether DCMM can use these settings.
    pub fn check(&self) -> Result<()> {
        if self.mode != ProxyMode::Own {
            return Ok(());
        }
        if self.host.is_empty() {
            return Err(Error::invalid("the proxy needs a host, for example 127.0.0.1"));
        }
        if !is_host(&self.host) {
            return Err(Error::invalid(format!("\"{}\" is not a host name or address", self.host)));
        }
        if self.port == 0 {
            return Err(Error::invalid("the proxy needs a port between 1 and 65535"));
        }
        Ok(())
    }

    /// The address without name and password, for the connection and the log.
    /// `None` unless a usable proxy of the player's own is chosen. Names are
    /// resolved by a SOCKS proxy, not on this PC.
    pub fn url(&self) -> Option<String> {
        if self.mode != ProxyMode::Own || self.check().is_err() {
            return None;
        }
        let scheme = match self.kind {
            ProxyKind::Http => "http",
            ProxyKind::Https => "https",
            ProxyKind::Socks5 => "socks5h",
        };
        Some(format!("{scheme}://{}:{}", self.host, self.port))
    }

    /// The hosts of the bypass list.
    pub fn bypass_hosts(&self) -> Vec<String> {
        self.bypass
            .split([',', ';', '\n', ' '])
            .map(|h| h.trim().trim_start_matches('*').to_ascii_lowercase())
            .filter(|h| !h.is_empty() && h.len() <= 253 && h.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_:/[]".contains(&b)))
            .take(50)
            .collect()
    }

    /// How it is said in the log.
    pub fn describe(&self) -> String {
        match self.mode {
            ProxyMode::System => "as set in Windows".into(),
            ProxyMode::Direct => "without a proxy".into(),
            ProxyMode::Own => match self.url() {
                Some(url) => format!("through {url}{}", if self.user.is_empty() { "" } else { " (with a user name)" }),
                None => "as set in Windows (the proxy entered is not complete)".into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(host: &str, port: u16) -> Proxy {
        Proxy { mode: ProxyMode::Own, host: host.into(), port, ..Proxy::default() }.sanitized()
    }

    #[test]
    fn what_was_typed_is_tidied() {
        let p = own("  http://Proxy.example.com:3128/ ", 0);
        assert_eq!((p.kind, p.host.as_str(), p.port), (ProxyKind::Http, "Proxy.example.com", 3128));
        assert_eq!(p.url().unwrap(), "http://Proxy.example.com:3128");
        let p = own("socks5://127.0.0.1:1080", 9);
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 1080));
        assert_eq!(p.url().unwrap(), "socks5h://127.0.0.1:1080", "names go through the proxy, too");
        assert_eq!(own("::1", 8080).url().unwrap(), "http://[::1]:8080");
        assert_eq!(own("[::1]:9000", 1).url().unwrap(), "http://[::1]:9000");
        let p = Proxy { bypass: "localhost; *.local,\n10.0.0.0/8  EXAMPLE.com, bad\"host".into(), ..own("a", 1) }.sanitized();
        assert_eq!(p.bypass, "localhost, .local, 10.0.0.0/8, example.com");
    }

    #[test]
    fn a_proxy_that_cannot_work_is_refused() {
        assert!(own("", 80).check().is_err());
        assert!(own("proxy", 0).check().is_err());
        for bad in ["a b", "a/b", "user@host", "-a", "a..b", "[zz]", "h\"x"] {
            assert!(own(bad, 80).check().is_err(), "{bad}");
            assert!(own(bad, 80).url().is_none());
        }
        assert!(own("proxy.example.com", 8080).check().is_ok());
        let off = Proxy { mode: ProxyMode::Direct, ..own("", 0) };
        assert!(off.check().is_ok() && off.url().is_none());
        assert_eq!(Proxy::default().describe(), "as set in Windows");
        assert_eq!(Proxy { user: "me".into(), ..own("h", 1) }.describe(), "through http://h:1 (with a user name)");
    }
}
