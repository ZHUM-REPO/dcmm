//! GameBanana's file servers, and where a file lies on each of them.
//!
//! A file's standard link (`https://gamebanana.com/dl/<id>`) is passed on by
//! GameBanana to `files.gamebanana.com` and from there to one of its file
//! servers (`filecache39.gamebanana.com` and so on). Every file server keeps
//! the same files under the same path, `https://<server>.gamebanana.com/
//! <section>/<file name>`, with the same size and date. So when the server
//! GameBanana picked fails, goes quiet or lacks the file, the rest of the
//! file can come from another one. GameBanana publishes the list of its file
//! servers, with their state and how much each sent in the last hour, at
//! [`LIST_URL`].
//!
//! No network access here: the shell fetches the list.

use crate::gamebanana;
use crate::util::percent_encode;
use serde_json::Value;

/// GameBanana's list of its file servers.
pub const LIST_URL: &str = "https://gamebanana.com/apiv11/Util/Fileservers?_nPage=1";

/// A file server that is up.
#[derive(Debug, Clone, PartialEq)]
pub struct FileServer {
    /// The first label of its host: `filecache39` for
    /// `filecache39.gamebanana.com`.
    pub name: String,
    /// Bytes per second it sent on average in the last hour (0 when the list
    /// does not say).
    pub rate: f64,
}

impl FileServer {
    pub fn host(&self) -> String {
        format!("{}.gamebanana.com", self.name)
    }
}

/// A host label as GameBanana names its servers: letters, digits and inner
/// hyphens. Anything else in the list is ignored rather than put in a URL.
fn is_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

/// Reads GameBanana's list: the servers that are up, the most active first
/// (a server that sent a lot in the last hour is plainly working). Servers
/// that are down, terminated or have an odd name are left out.
pub fn parse(list: &Value) -> Vec<FileServer> {
    let Some(records) = list.get("_aRecords").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut servers: Vec<FileServer> = records
        .iter()
        .filter(|r| r.get("_sState").and_then(Value::as_str) == Some("up"))
        .filter_map(|r| {
            let name = r.get("_sDomain")?.as_str()?.trim().to_ascii_lowercase();
            if !is_server_name(&name) {
                return None;
            }
            let rate = r
                .pointer("/_aStats/_a1hr/_fRate")
                .and_then(Value::as_f64)
                .filter(|rate| rate.is_finite() && *rate >= 0.0)
                .unwrap_or(0.0);
            Some(FileServer { name, rate })
        })
        .collect();
    servers.sort_by(|a, b| b.rate.total_cmp(&a.rate).then_with(|| a.name.cmp(&b.name)));
    servers.dedup_by(|a, b| a.name == b.name);
    servers
}

/// A file name as GameBanana stores it (`pak86_dir_eda44.zip`): one path
/// segment, nothing that could step out of the section's folder.
fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name.contains("..")
        && !name.chars().any(char::is_control)
}

/// Where a file of a submission of `model` (`Mod`, `Sound`, `Wip`) lies on
/// one file server, or `None` for a name that cannot be a stored file.
pub fn file_url(server: &FileServer, model: &str, file_name: &str) -> Option<String> {
    if !is_file_name(file_name) || !is_server_name(&server.name) {
        return None;
    }
    Some(format!(
        "https://{}/{}/{}",
        server.host(),
        gamebanana::file_section(model),
        percent_encode(file_name, "")
    ))
}

/// The other servers to try for a file, in order, leaving out the hosts in
/// `skip` (the ones that already failed), at most `max` of them.
pub fn mirrors(servers: &[FileServer], model: &str, file_name: &str, skip: &[String], max: usize) -> Vec<String> {
    servers
        .iter()
        .filter(|s| !skip.iter().any(|host| host.eq_ignore_ascii_case(&s.host())))
        .filter_map(|s| file_url(s, model, file_name))
        .take(max)
        .collect()
}

/// The host of a URL DCMM downloads from, for the log and the Downloads
/// page: `filecache39.gamebanana.com`.
pub fn host_of(url: &str) -> String {
    gamebanana::https_host(url).unwrap_or_else(|| {
        // Tests talk plain HTTP to a local server.
        url.split("://")
            .nth(1)
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .unwrap_or(url)
            .to_ascii_lowercase()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list() -> Value {
        json!({
            "_aMetadata": { "_nRecordCount": 6, "_bIsComplete": true },
            "_aRecords": [
                { "_idRow": 1, "_sDomain": "filecache20", "_sState": "up",
                  "_aStats": { "_a1hr": { "_fRate": 1680936.5, "_nRequests": 3514, "_nBytesSent": 1 } } },
                { "_idRow": 13, "_sDomain": "filecache39", "_sState": "up",
                  "_aStats": { "_a1hr": { "_fRate": 2100000, "_nRequests": 7780, "_nBytesSent": 1 } } },
                { "_idRow": 2, "_sDomain": "filecache25", "_sState": "terminated",
                  "_aStats": { "_a1hr": { "_fRate": 0, "_nRequests": 0, "_nBytesSent": 0 } } },
                { "_idRow": 3, "_sDomain": "filecache26", "_sState": "down" },
                { "_idRow": 4, "_sDomain": "evil.example.com/x", "_sState": "up" },
                { "_idRow": 5, "_sDomain": "FileCache50", "_sState": "up" }
            ]
        })
    }

    #[test]
    fn only_servers_that_are_up_are_kept_the_most_active_first() {
        let servers = parse(&list());
        let names: Vec<&str> = servers.iter().map(|s| s.name.as_str()).collect();
        // No rate is known for filecache50: it comes last, not never.
        assert_eq!(names, ["filecache39", "filecache20", "filecache50"]);
        assert_eq!(servers[0].host(), "filecache39.gamebanana.com");
        assert!((servers[1].rate - 1680936.5).abs() < 1e-6);
        assert!(parse(&json!({})).is_empty());
        assert!(parse(&json!({ "_aRecords": "nope" })).is_empty());
    }

    #[test]
    fn a_file_has_the_same_path_on_every_server() {
        let servers = parse(&list());
        assert_eq!(
            file_url(&servers[0], "Mod", "pak86_dir_eda44.zip").as_deref(),
            Some("https://filecache39.gamebanana.com/mods/pak86_dir_eda44.zip")
        );
        assert_eq!(
            file_url(&servers[0], "Sound", "my sound (v2).zip").as_deref(),
            Some("https://filecache39.gamebanana.com/sounds/my%20sound%20%28v2%29.zip")
        );
        assert_eq!(
            file_url(&servers[0], "Wip", "a.7z").as_deref(),
            Some("https://filecache39.gamebanana.com/wips/a.7z")
        );
        for bad in ["", "../x.zip", "a/b.zip", "a\\b.zip", ".hidden", "x\n.zip"] {
            assert_eq!(file_url(&servers[0], "Mod", bad), None, "{bad:?}");
        }
    }

    #[test]
    fn mirrors_leave_out_the_servers_that_failed() {
        let servers = parse(&list());
        let all = mirrors(&servers, "Mod", "f.zip", &[], 5);
        assert_eq!(all.len(), 3);
        let rest = mirrors(&servers, "Mod", "f.zip", &["FILECACHE39.gamebanana.com".to_string()], 5);
        assert_eq!(
            rest,
            [
                "https://filecache20.gamebanana.com/mods/f.zip",
                "https://filecache50.gamebanana.com/mods/f.zip"
            ]
        );
        assert_eq!(mirrors(&servers, "Mod", "f.zip", &[], 1).len(), 1);
    }

    #[test]
    fn hosts_for_the_log() {
        assert_eq!(host_of("https://filecache39.gamebanana.com/mods/a.zip"), "filecache39.gamebanana.com");
        assert_eq!(host_of("https://gamebanana.com/dl/123"), "gamebanana.com");
        assert_eq!(host_of("http://127.0.0.1:5000/file.zip"), "127.0.0.1:5000");
    }
}
