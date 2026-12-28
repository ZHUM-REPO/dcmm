pub mod alone;
pub mod commons;
pub mod discord;
pub mod downloads;
pub mod ending;
pub mod firewall;
pub mod follow;
pub mod game_process;
pub mod game_watch;
pub mod hold;
pub mod http;
pub mod links;
pub mod match_data;
pub mod net;
pub mod opening;
pub mod page;
pub mod pc;
pub mod sessions;
pub mod plugins;
pub mod cards;
pub mod scans;
pub mod sites;
pub mod steam_account;
pub mod steam_line;
pub mod steam_login;
pub mod system_notice;
pub mod transfer;
pub mod updater;
pub mod vanilla;
pub mod window_thread;
#[cfg(windows)]
pub mod windows;

/// Removes a file nobody needs any more. When that does not work nothing is
/// lost, and the log says so.
pub async fn discard_file(path: impl AsRef<std::path::Path>) {
    let path = path.as_ref();
    match tokio::fs::remove_file(path).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => log::warn!("left behind: {} ({e})", path.display()),
        _ => {}
    }
}
