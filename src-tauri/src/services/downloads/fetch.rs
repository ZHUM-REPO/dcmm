//! Fetching the file of a download, from the server GameBanana names or
//! another of its servers.

use super::*;
use crate::services::{scans, sites};
use dcmm_core::sites::Use;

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

/// Where a file is fetched from, and what may be asked on the way.
struct Place<'a> {
    client: reqwest::Client,
    url: String,
    mirrors: Box<dyn Mirrors + Send + 'a>,
    allowed: Box<dyn Fn(&str) -> bool + Send + Sync + 'a>,
    size: Option<u64>,
    md5: Option<String>,
    sha256: Option<String>,
}

/// A site has no other servers to try.
struct NoMirrors;

impl Mirrors for NoMirrors {
    fn find<'a>(&'a self, _skip: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }
}

fn of_gamebanana<'a>(state: &'a AppState, request: &'a DownloadRequest, chosen: String) -> Place<'a> {
    // The URL is always rebuilt from the file id; nothing from the UI or the
    // API response is trusted as a download location.
    let usual = gamebanana::download_url(request.file_id);
    // The server chosen in Settings first; GameBanana's own pick if it fails.
    let first = fileservers::file_url(&FileServer { name: chosen, rate: 0.0 }, &request.model, &request.file_name);
    if let Some(first) = &first {
        log::info!("trying the chosen file server first: {first}");
    }
    Place {
        client: state.http.client(),
        url: first.clone().unwrap_or_else(|| usual.clone()),
        mirrors: Box::new(GameBananaMirrors { http: &state.http, model: &request.model, file_name: &request.file_name, usual: first.is_some().then_some(usual) }),
        allowed: Box::new(is_allowed_host),
        size: None,
        md5: request.md5.clone(),
        sha256: None,
    }
}

/// Ends a download that GameBanana's scan speaks against.
async fn scanned(state: &AppState, id: &str, request: &DownloadRequest) -> Result<(), Stop> {
    let scans::Looked { scan, requires } = scans::of_file(state, &request.model, request.item_id, request.file_id).await;
    state.downloads.update(id, |item| item.requires = requires);
    log::info!("GameBanana's scan of \"{}\": {:?}", request.file_name, scan.state);
    let Some(why) = scans::refusal(&scan, &request.file_name, request.unscanned) else { return Ok(()) };
    state.downloads.update(id, |item| item.scan = Some(scan.clone()));
    Err(failed(why, true))
}

/// The file as the site's list has it now: the request only names it.
async fn of_site(state: &AppState, from: &FromSite) -> Result<Place<'static>, Stop> {
    let name = &from.site_name;
    let (site, file) = {
        let mut book = state.sites();
        let site = book.get(&from.site).map_err(|_| failed(format!("\"{name}\" is not among your mod sources any more."), false))?.clone();
        sites::usable(&site, "nothing is downloaded from it").map_err(|e| failed(e.message, true))?;
        let release = book.mods(&from.site).iter().find(|m| m.id == from.listing).and_then(|m| m.release.clone());
        let release = release.ok_or_else(|| failed(format!("\"{name}\" does not offer this mod any more."), false))?;
        let file = release.files.into_iter().find(|f| f.id == from.file.id).filter(|_| release.revision == from.file.revision);
        let file = file.ok_or_else(|| failed(format!("\"{name}\" has another version of this mod now. Open its page in the store and install that one."), false))?;
        (site, file)
    };
    let url = sites::file_address(state, &site, &file.place).await.map_err(|e| failed(e.message, true))?;
    let client = sites::client(state, &site.hosts, Use::Files).await.map_err(|e| failed(e.message, true))?;
    log::info!("sites: \"{name}\" gives {} from {}", file.name, url.host_str().unwrap_or_default());
    let hosts = site.hosts;
    Ok(Place {
        client,
        url: url.into(),
        mirrors: Box::new(NoMirrors),
        allowed: Box::new(move |url| reqwest::Url::parse(url).is_ok_and(|url| hosts.check(Use::Files, &url).is_ok())),
        size: file.size,
        md5: file.md5,
        sha256: file.sha256,
    })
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
    let parts = state.downloads.parts_dir();
    let (faster, chosen) = {
        let manager = lock(&state.manager);
        (manager.settings().faster_downloads, manager.settings().file_server.clone())
    };
    let place = match &request.site {
        Some(from) => of_site(&state, from).await?,
        None => {
            scanned(&state, id, request).await?;
            of_gamebanana(&state, request, chosen)
        }
    };
    let job = Transfer {
        client: &place.client,
        url: &place.url,
        mirrors: &*place.mirrors,
        file_id: request.file_id,
        size_hint: place.size.unwrap_or(request.file_size),
        md5: place.md5.as_deref().filter(|m| resume::is_md5(m)),
        sha256: place.sha256.as_deref(),
        exact: place.size,
        site: request.site.as_ref().map(|s| s.site_name.as_str()),
        parts: &parts,
        cancel,
        pause,
        allowed: &*place.allowed,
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
    crate::services::discard_file(&record).await;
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
