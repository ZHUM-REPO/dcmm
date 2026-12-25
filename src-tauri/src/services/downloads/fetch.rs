//! Fetching the file of a download, from the server GameBanana names or
//! another of its servers.

use super::*;

/// A server that sends nothing for this long is left for another one.
const STALL: Duration = Duration::from_secs(20);

/// GameBanana's list of file servers is read at most this often.
const SERVER_LIST_TTL: Duration = Duration::from_secs(60 * 60);

/// GameBanana's other file servers, looked up (and cached for an hour) the
/// first time a download needs one.
struct GameBananaMirrors<'a> {
    http: &'a Http,
    model: &'a str,
    file_name: &'a str,
    /// GameBanana's own link, when another server was tried first.
    usual: Option<String>,
}

impl Mirrors for GameBananaMirrors<'_> {
    fn find<'a>(&'a self, skip: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            let most = crate::services::transfer::MAX_SOURCES - 1;
            match self.http.json(fileservers::LIST_URL, SERVER_LIST_TTL).await {
                Ok(list) => {
                    let servers = fileservers::parse(&list);
                    let mut urls: Vec<String> = self.usual.iter().cloned().collect();
                    urls.extend(fileservers::mirrors(&servers, self.model, self.file_name, skip, most - urls.len()));
                    log::info!(
                        "GameBanana lists {} file server(s) that are up; {} to try for {}",
                        servers.len(),
                        urls.len(),
                        self.file_name
                    );
                    urls
                }
                Err(e) => {
                    log::warn!("GameBanana's list of file servers could not be read ({}); no other server to try", e.message);
                    self.usual.iter().cloned().collect()
                }
            }
        })
    }
}

/// Fetches the archive into the file's part (continuing a part that is
/// already there) and moves it to `path` once it is complete and checked.
pub(super) async fn fetch(
    app: &AppHandle,
    id: &str,
    request: &DownloadRequest,
    cancel: &AtomicBool,
    pause: &AtomicBool,
    path: &Path,
) -> Result<(), Stop> {
    let state = app.state::<AppState>();
    // The URL is always rebuilt from the file id; nothing from the UI or the
    // API response is trusted as a download location.
    let usual = gamebanana::download_url(request.file_id);
    let parts = state.downloads.parts_dir();
    let (faster, chosen) = {
        let manager = lock(&state.manager);
        (manager.settings().faster_downloads, manager.settings().file_server.clone())
    };
    // The server chosen in Settings first; GameBanana's own pick if it fails.
    let first = fileservers::file_url(&FileServer { name: chosen, rate: 0.0 }, &request.model, &request.file_name);
    if let Some(first) = &first {
        log::info!("trying the chosen file server first: {first}");
    }
    let url = first.clone().unwrap_or_else(|| usual.clone());
    let mirrors = GameBananaMirrors {
        http: &state.http,
        model: &request.model,
        file_name: &request.file_name,
        usual: first.is_some().then_some(usual),
    };
    let client = state.http.client();
    let job = Transfer {
        client: &client,
        url: &url,
        mirrors: &mirrors,
        file_id: request.file_id,
        size_hint: request.file_size,
        md5: request.md5.as_deref().filter(|m| resume::is_md5(m)),
        parts: &parts,
        cancel,
        pause,
        allowed: is_allowed_host,
        pieces: if faster { resume::MAX_PIECES } else { 1 },
        min_piece: MIN_PIECE,
        stall: STALL,
    };
    let mut last_emit: Option<Instant> = None;
    let size = transfer(&job, |p| {
        if last_emit.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
            last_emit = Some(Instant::now());
            state.downloads.update(id, |item| {
                item.received = p.received;
                item.total = p.total;
                item.speed = p.speed;
                item.server = p.server.clone();
                item.pieces = p.pieces.max(1) as u32;
                item.switched = p.switched.clone();
                item.quiet = p.quiet;
                item.slow = p.slow;
            });
            state.downloads.emit(app);
        }
    })
    .await?;

    // The finished part becomes the archive the installer reads.
    let (part, record) = resume::part_paths(&parts, request.file_id);
    let (from, to) = (part.clone(), path.to_path_buf());
    tokio::task::spawn_blocking(move || util::patiently(|| std::fs::rename(&from, &to)))
        .await
        .map_err(|e| failed(format!("the download stopped unexpectedly: {e}"), true))?
        .map_err(|e| failed(format!("could not move the download into place: {e}"), true))?;
    let _ = tokio::fs::remove_file(&record).await;
    state.downloads.update(id, |item| {
        item.received = size;
        item.total = size;
        item.speed = 0;
        item.switched = None;
        item.quiet = 0;
        item.slow = false;
    });
    log::info!("downloaded \"{}\" ({size} bytes)", request.name);
    Ok(())
}
