//! DCMM updating itself: the rules, without any network access.
//!
//! How an update travels:
//!
//! 1. A small version file is published next to the installer:
//!    `channels/experimental.json` for every version, `channels/stable.json`
//!    for those that were tried in the running game ([`Channel`]). It names
//!    the version, the installer, its size and SHA-256, and carries an Ed25519
//!    signature over exactly those values.
//! 2. The desktop shell downloads the version file, and [`Manifest::verify`]
//!    accepts it only if the signature matches the public key built into the
//!    program and the installer lies at the one published location.
//! 3. The installer is downloaded in the background, checked against size and
//!    SHA-256 ([`check_file`]) and remembered as *pending* ([`Pending`]).
//! 4. At the next start [`on_start`] decides: install it, clean up after a
//!    finished update, or give up after repeated failures.
//!
//! The signature is what makes this safe: without the private key nobody can
//! make a copy of DCMM install a file, even if they control the download
//! location or the connection.
//!
//! The version files also say where DCMM's own small server is
//! ([`Manifest::server`]), with a signature of its own. So it can move without
//! a new version of DCMM.
//!
//! Until 1.0.0.30 versions were counted in another way ([`Version`]), with
//! three numbers, and a copy from then cannot read a fourth. Those copies look
//! at `latest.json` and `stable.json`. There the same installers stand under a
//! number of the old kind, 1.30.0 for 1.0.0.30, which brings them over.

use crate::error::{Error, Result};
use crate::util;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Where the version file of every version is published.
pub const EXPERIMENTAL_URL: &str = "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/channels/experimental.json";
/// Where the version file of the newest Stable version is published.
pub(crate) const STABLE_URL: &str = "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/channels/stable.json";
/// Installers are only ever fetched from below this address.
pub(crate) const DOWNLOAD_PREFIX: &str = "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/";
/// The only host the updater talks to.
pub const UPDATE_HOST: &str = "raw.githubusercontent.com";
/// Public half of the key that signs releases (Ed25519, base64). The private
/// half is kept by the maintainer and is not part of the source.
pub const PUBLIC_KEY: &str = "FGpTg0daIkyWp5uYvZ4JOrsqg3i8OKw/6DLaPNDy8RA=";

/// No installer is anywhere near this size; a larger claim is refused.
pub(crate) const MAX_INSTALLER_BYTES: u64 = 200 * 1024 * 1024;
/// A version file larger than this is refused unread.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// How often a downloaded update is tried before it is dropped.
pub const MAX_INSTALL_ATTEMPTS: u32 = 2;

const PENDING_FILE: &str = "pending.json";
/// How versions are counted since 1.0.0.30, for records that name some.
const COUNTING: u32 = 2;
const SIGNED_PREFIX: &str = "dcmm-update-v1";
const SIGNED_SERVER_PREFIX: &str = "dcmm-server-v1";

/// Which versions of DCMM a copy fetches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    /// Only finished versions that were tried in the running game, for those
    /// who choose it. The first one is 1.0.0.
    Stable,
    /// Every version, as soon as it is published. Where every copy starts, and
    /// what a file from before 0.99.0 means, which does not name a channel.
    #[default]
    Experimental,
}

impl Channel {
    /// Where this channel's newest version is announced.
    pub fn url(self) -> &'static str {
        match self {
            Channel::Stable => STABLE_URL,
            Channel::Experimental => EXPERIMENTAL_URL,
        }
    }

    /// Whether a version that came through `other` may be installed. What is
    /// Stable was in Experimental before, so it is right for both.
    pub fn takes(self, other: Channel) -> bool {
        self == Channel::Experimental || other == Channel::Stable
    }
}

impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Channel::Stable => "Stable",
            Channel::Experimental => "Experimental",
        })
    }
}

/// `major.stable.fixes.experimental`, numbers only. 1.2.0 is a version for
/// Stable, and 1.2.1 the same with the first bugs fixed that were reported.
/// 1.2.1.19 is the nineteenth Experimental version after that; the last number
/// is left out when it is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64, pub u64);

impl Version {
    /// What a version is called today that was counted in the old way, in
    /// which each had a middle number of its own: 1.28.0 is 1.0.0.28. For
    /// copies that still count so, later ones go on from there: 1.0.1 is
    /// 1.100.0, and 1.1.0 is 1.1000.0.
    fn counted_today(self) -> Version {
        match self {
            Version(1, n, 0, 0) => Version(1, n / 1000, n / 100 % 10, n % 100),
            other => other,
        }
    }

    pub fn parse(text: &str) -> Option<Version> {
        let mut numbers = [0u64; 4];
        let mut found = 0;
        for part in text.trim().trim_start_matches('v').split('.') {
            if part.is_empty() || part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *numbers.get_mut(found)? = part.parse().ok()?;
            found += 1;
        }
        let [major, stable, fixes, experimental] = numbers;
        (found >= 3).then_some(Version(major, stable, fixes, experimental))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        if self.3 > 0 { write!(f, ".{}", self.3) } else { Ok(()) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installer {
    /// File name, e.g. `DCMM-0.3.0-setup.exe`.
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

/// The published version file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: String,
    /// What changed, for the user. Not covered by the signature and only ever
    /// shown as plain text.
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub published: String,
    pub installer: Installer,
    /// Ed25519 signature (base64) over [`signed_message`].
    pub signature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerAddress>,
}

/// Where DCMM's own small server is (`server/` in the repository).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerAddress {
    /// `https://` and a host. Empty: there is none any more.
    pub url: String,
    /// Ed25519 signature (base64) over [`signed_server`].
    pub signature: String,
}

/// The exact bytes the signature of the server's address covers.
fn signed_server(url: &str) -> String {
    format!("{SIGNED_SERVER_PREFIX}\n{url}\n")
}

/// The exact bytes a release signature covers.
pub(crate) fn signed_message(version: &str, sha256: &str, size: u64) -> String {
    format!("{SIGNED_PREFIX}\n{version}\n{sha256}\n{size}\n")
}

fn decode_key(public_key: &str) -> Result<VerifyingKey> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(public_key.trim())
        .map_err(|e| Error::invalid(format!("the update key is not valid base64 ({e})")))?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| Error::invalid("the update key has the wrong length"))?;
    VerifyingKey::from_bytes(&bytes).map_err(|e| Error::invalid(format!("the update key is not usable ({e})")))
}

/// Checks a signature over [`signed_message`].
pub(crate) fn verify_signature(version: &str, sha256: &str, size: u64, signature: &str, public_key: &str) -> Result<()> {
    verify_text(&signed_message(version, sha256, size), signature, public_key)
}

fn verify_text(text: &str, signature: &str, public_key: &str) -> Result<()> {
    let key = decode_key(public_key)?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(signature.trim())
        .map_err(|_| Error::invalid("the update's signature is not readable"))?;
    let signature = Signature::from_slice(&raw).map_err(|_| Error::invalid("the update's signature has the wrong length"))?;
    key.verify(text.as_bytes(), &signature)
        .map_err(|_| Error::invalid("the update's signature does not match; the update was refused"))
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `DCMM-<version>-setup.exe` and nothing else: the name becomes a file name
/// on disk and is later started.
pub(crate) fn installer_name(version: &Version) -> String {
    format!("DCMM-{version}-setup.exe")
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Manifest> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(Error::invalid("the version file is unexpectedly large"));
        }
        serde_json::from_slice(bytes).map_err(|e| Error::invalid(format!("the version file could not be read ({e})")))
    }

    /// Accepts the version file only if every value is well-formed, the
    /// installer lies at the published location and the signature is valid.
    /// Returns the version it announces.
    pub fn verify(&self, public_key: &str) -> Result<Version> {
        let version = Version::parse(&self.version)
            .ok_or_else(|| Error::invalid(format!("the version file names an unreadable version ({:?})", self.version)))?;
        if !is_sha256_hex(&self.installer.sha256) {
            return Err(Error::invalid("the version file has no valid checksum"));
        }
        if self.installer.size == 0 || self.installer.size > MAX_INSTALLER_BYTES {
            return Err(Error::invalid(format!(
                "the version file claims an installer of {} bytes",
                self.installer.size
            )));
        }
        let expected_name = installer_name(&version);
        if self.installer.name != expected_name {
            return Err(Error::invalid(format!(
                "the installer is called {:?}, expected {expected_name:?}",
                self.installer.name
            )));
        }
        let expected_url = format!("{DOWNLOAD_PREFIX}{expected_name}");
        if self.installer.url != expected_url {
            return Err(Error::invalid(format!(
                "the installer address {:?} is not the published location",
                self.installer.url
            )));
        }
        verify_signature(
            &version.to_string(),
            &self.installer.sha256,
            self.installer.size,
            &self.signature,
            public_key,
        )?;
        // The signature covers the canonical spelling; refuse "v0.3.0" or
        // " 0.3.0" so the text shown to the user is what was signed.
        if self.version != version.to_string() {
            return Err(Error::invalid("the version in the version file is not in canonical form"));
        }
        Ok(version)
    }

    /// Where DCMM's own small server is: an empty text if there is none any
    /// more, `None` if the version file says nothing about it.
    pub fn server(&self, public_key: &str) -> Result<Option<String>> {
        let Some(ServerAddress { url, signature }) = &self.server else { return Ok(None) };
        verify_text(&signed_server(url), signature, public_key)?;
        let host = url.strip_prefix("https://").unwrap_or_default();
        let is_host = host.contains('.') && host.len() <= 200 && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
        if !url.is_empty() && !is_host {
            return Err(Error::invalid(format!("{url:?} is no address of a server")));
        }
        Ok(Some(url.clone()))
    }
}

/// SHA-256 of a file as lower-case hex, and its size.
pub fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut file = fs::File::open(path).map_err(|e| Error::io("open", path, e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer).map_err(|e| Error::io("read", path, e))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    let digest = hasher.finalize();
    let hex = digest.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok((hex, size))
}

/// Fails unless the file has exactly the expected size and checksum.
pub fn check_file(path: &Path, sha256: &str, size: u64) -> Result<()> {
    let (actual_hash, actual_size) = hash_file(path)?;
    if actual_size != size {
        return Err(Error::invalid(format!(
            "{} has {actual_size} bytes, expected {size}",
            path.display()
        )));
    }
    if actual_hash != sha256 {
        return Err(Error::invalid(format!(
            "{} does not have the expected checksum",
            path.display()
        )));
    }
    Ok(())
}

/// A downloaded, verified installer waiting for the next start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub version: String,
    /// File name inside the updates folder.
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub signature: String,
    #[serde(default)]
    pub notes: String,
    /// The channel it was found in.
    #[serde(default)]
    pub channel: Channel,
    /// How often the installer has been started for this version.
    #[serde(default)]
    pub attempts: u32,
    /// The version that was running when the installer was last started.
    #[serde(default)]
    pub from_version: String,
    #[serde(default)]
    pub downloaded_at: i64,
    /// How the versions here are counted. A copy from before 1.0.0.30 does not
    /// say it, and means the old way.
    #[serde(default)]
    counting: u32,
}

impl Pending {
    pub fn from_manifest(manifest: &Manifest, version: &Version, channel: Channel) -> Pending {
        Pending {
            channel,
            version: version.to_string(),
            file: installer_name(version),
            size: manifest.installer.size,
            sha256: manifest.installer.sha256.clone(),
            signature: manifest.signature.clone(),
            notes: manifest.notes.clone(),
            attempts: 0,
            from_version: String::new(),
            downloaded_at: util::now_unix(),
            counting: COUNTING,
        }
    }

    fn today(&self, version: &str) -> Option<Version> {
        Version::parse(version).map(|v| if self.counting < COUNTING { v.counted_today() } else { v })
    }

    /// Which version waits here, as it is called today.
    pub fn target(&self) -> Option<Version> {
        self.today(&self.version)
    }

    /// Which version started the installer, as it is called today.
    pub fn came_from(&self) -> Option<String> {
        self.today(&self.from_version).map(|v| v.to_string())
    }

    pub fn load(dir: &Path) -> Result<Option<Pending>> {
        util::read_json(&dir.join(PENDING_FILE))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        util::write_json(&dir.join(PENDING_FILE), self)
    }

    pub fn installer_path(&self, dir: &Path) -> PathBuf {
        dir.join(&self.file)
    }

    /// The stored record is checked again before anything is started: version,
    /// file name, signature and the file itself.
    pub fn verify(&self, dir: &Path, public_key: &str) -> Result<Version> {
        let version = Version::parse(&self.version)
            .ok_or_else(|| Error::invalid(format!("the stored update names an unreadable version ({:?})", self.version)))?;
        if self.file != installer_name(&version) {
            return Err(Error::invalid(format!("the stored update names an unexpected file ({:?})", self.file)));
        }
        verify_signature(&version.to_string(), &self.sha256, self.size, &self.signature, public_key)?;
        check_file(&self.installer_path(dir), &self.sha256, self.size)?;
        Ok(version)
    }
}

/// Removes everything in the updates folder (downloads, partial downloads, the
/// record). Missing files are fine.
pub fn clear(dir: &Path) -> Result<()> {
    util::remove_dir_if_exists(dir)
}

/// Drops a waiting download that `channel` does not take: somebody who went
/// from Experimental to Stable does not get the Experimental version that was fetched
/// before. Says which version that was.
pub fn drop_foreign(dir: &Path, channel: Channel) -> Option<String> {
    let pending = Pending::load(dir).ok()??;
    if channel.takes(pending.channel) {
        return None;
    }
    log::info!("selfupdate: {} was fetched for {}, and {channel} is chosen now: dropped", pending.version, pending.channel);
    if let Err(e) = clear(dir) {
        log::warn!("selfupdate: could not clear {}: {e}", dir.display());
    }
    Some(pending.version)
}

/// What to do about a downloaded update when the program starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartAction {
    /// Nothing is waiting.
    Nothing,
    /// The running version is the downloaded one (or newer): the update went
    /// through, the leftovers were removed.
    Finished { version: String, from_version: String },
    /// Start this installer, then exit. The attempt has been recorded.
    Install { version: String, installer: PathBuf },
    /// The update was dropped (bad record, bad file, or too many attempts).
    GaveUp { version: String, reason: String },
}

/// Looks at the updates folder and decides. `current` is the running version,
/// `channel` the one the player chose.
///
/// Every outcome other than `Nothing` and `Install` leaves the folder empty,
/// so a broken download can never block the program from starting.
pub fn on_start(dir: &Path, current: &str, public_key: &str, channel: Channel) -> StartAction {
    let pending = match Pending::load(dir) {
        Ok(Some(pending)) => pending,
        Ok(None) => {
            // A partial download from a run that was closed early.
            if dir.is_dir() {
                if let Err(e) = clear(dir) {
                    log::warn!("selfupdate: could not clear {}: {e}", dir.display());
                }
            }
            return StartAction::Nothing;
        }
        Err(e) => {
            log::warn!("selfupdate: could not read the stored update: {e}");
            if let Err(e) = clear(dir) {
                log::warn!("selfupdate: could not clear {}: {e}", dir.display());
            }
            return StartAction::Nothing;
        }
    };
    let give_up = |reason: String| {
        log::error!("selfupdate: dropping the downloaded update {}: {reason}", pending.version);
        if let Err(e) = clear(dir) {
            log::warn!("selfupdate: could not clear {}: {e}", dir.display());
        }
        StartAction::GaveUp {
            version: pending.version.clone(),
            reason,
        }
    };
    let Some(running) = Version::parse(current) else {
        return give_up(format!("the running version {current:?} is unreadable"));
    };
    let Some(target) = pending.target() else {
        return give_up("its version is unreadable".into());
    };
    if running >= target {
        let from_version = pending.came_from().unwrap_or_default();
        log::info!(
            "selfupdate: now running {running}; the downloaded update {target} is done{}{}",
            if from_version.is_empty() { String::new() } else { format!(" (updated from {from_version})") },
            if pending.counting < COUNTING { format!("; it was announced as {}", pending.version) } else { String::new() }
        );
        if let Err(e) = clear(dir) {
            log::warn!("selfupdate: could not clear {}: {e}", dir.display());
        }
        return StartAction::Finished { version: target.to_string(), from_version };
    }
    if drop_foreign(dir, channel).is_some() {
        return StartAction::Nothing;
    }
    if pending.attempts >= MAX_INSTALL_ATTEMPTS {
        return give_up(format!(
            "the installer was started {} times and version {running} is still running",
            pending.attempts
        ));
    }
    if let Err(e) = pending.verify(dir, public_key) {
        return give_up(e.to_string());
    }
    let mut next = pending.clone();
    next.attempts += 1;
    next.from_version = running.to_string();
    if pending.counting < COUNTING {
        log::info!("selfupdate: {target} was fetched by an older DCMM, as {}", pending.version);
    }
    if let Err(e) = next.save(dir) {
        // Without the counter a failing installer would run at every start.
        return give_up(format!("the attempt could not be recorded ({e})"));
    }
    log::info!(
        "selfupdate: update {target} is ready (attempt {} of {MAX_INSTALL_ATTEMPTS})",
        next.attempts
    );
    StartAction::Install {
        version: target.to_string(),
        installer: next.installer_path(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn test_key() -> (SigningKey, String) {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let public = base64::engine::general_purpose::STANDARD.encode(signing.verifying_key().to_bytes());
        (signing, public)
    }

    fn sign(signing: &SigningKey, version: &str, sha256: &str, size: u64) -> String {
        let signature = signing.sign(signed_message(version, sha256, size).as_bytes());
        base64::engine::general_purpose::STANDARD.encode(signature.to_bytes())
    }

    fn manifest_for(signing: &SigningKey, version: &str, bytes: &[u8]) -> Manifest {
        let sha256 = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let name = format!("DCMM-{version}-setup.exe");
        Manifest {
            version: version.into(),
            notes: "Fixes.".into(),
            published: "2026-12-16".into(),
            installer: Installer {
                url: format!("{DOWNLOAD_PREFIX}{name}"),
                name,
                size: bytes.len() as u64,
                sha256: sha256.clone(),
            },
            signature: sign(signing, version, &sha256, bytes.len() as u64),
            server: None,
        }
    }

    #[test]
    fn the_address_of_dcmms_server_is_signed_as_well() {
        let (signing, public) = test_key();
        let at = |url: &str| ServerAddress { url: url.into(), signature: base64::engine::general_purpose::STANDARD.encode(signing.sign(signed_server(url).as_bytes()).to_bytes()) };
        let mut manifest = manifest_for(&signing, "1.1.0.1", b"abc");
        assert_eq!(manifest.server(&public).unwrap(), None, "nothing is said about it");
        for good in ["https://dcmm.example.workers.dev", ""] {
            manifest.server = Some(at(good));
            assert_eq!(manifest.server(&public).unwrap().as_deref(), Some(good));
        }
        // It has nothing to do with the version, and copies that do not know it pass it over.
        assert_eq!(manifest.verify(&public).unwrap(), Version(1, 1, 0, 1));
        let read = Manifest::parse(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert_eq!(read, manifest);
        // Somebody else's address with this signature, or a signed one that is none.
        manifest.server = Some(ServerAddress { url: "https://other.example".into(), ..at("https://dcmm.example.workers.dev") });
        assert!(manifest.server(&public).is_err());
        for bad in ["http://dcmm.example", "https://dcmm.example/path", "https://me@dcmm.example", "https://dcmm.example:8443", "https://localhost", "dcmm.example"] {
            manifest.server = Some(at(bad));
            assert!(manifest.server(&public).is_err(), "{bad}");
        }
    }

    /// An updates folder holding a verified download of `version`.
    fn pending_dir(signing: &SigningKey, version: &str) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("updates");
        fs::create_dir_all(&dir).unwrap();
        let bytes = b"installer bytes";
        let manifest = manifest_for(signing, version, bytes);
        let parsed = Version::parse(version).unwrap();
        let pending = Pending::from_manifest(&manifest, &parsed, Channel::Experimental);
        fs::write(pending.installer_path(&dir), bytes).unwrap();
        pending.save(&dir).unwrap();
        (tmp, dir)
    }

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(Version::parse("0.2.0"), Some(Version(0, 2, 0, 0)));
        assert_eq!(Version::parse("v1.10.3"), Some(Version(1, 10, 3, 0)));
        assert_eq!(Version::parse("1.0.0.30"), Some(Version(1, 0, 0, 30)));
        assert!(Version::parse("0.10.0").unwrap() > Version::parse("0.9.9").unwrap());
        assert!(Version::parse("1.0.0").unwrap() > Version::parse("0.99.99").unwrap());
        for bad in ["", "1", "1.2", "1.2.3.4.5", "1.2.3.", "1.0.0+30", "1.2.x", "1..3", "-1.2.3", "1.2.3-beta", "1.2.99999999999"] {
            assert_eq!(Version::parse(bad), None, "{bad:?} should not parse");
        }
        assert_eq!((Version(0, 3, 0, 0).to_string(), Version(1, 0, 0, 30).to_string()), ("0.3.0".into(), "1.0.0.30".into()));
        // Each is newer than the one before it.
        let row = ["0.99.0", "1.0.0", "1.0.0.28", "1.0.0.30", "1.0.1", "1.0.1.1", "1.1.0", "1.1.0.1", "1.1.1"].map(|v| Version::parse(v).unwrap());
        assert!(row.windows(2).all(|two| two[0] < two[1]));
    }

    #[test]
    fn the_built_in_key_is_a_valid_key() {
        decode_key(PUBLIC_KEY).unwrap();
        for channel in [Channel::Stable, Channel::Experimental] {
            assert!(channel.url().starts_with(DOWNLOAD_PREFIX), "{channel}");
        }
        assert!(DOWNLOAD_PREFIX.starts_with(&format!("https://{UPDATE_HOST}/")));
    }

    #[test]
    fn a_signed_manifest_is_accepted() {
        let (signing, public) = test_key();
        let manifest = manifest_for(&signing, "0.3.0", b"abc");
        assert_eq!(manifest.verify(&public).unwrap(), Version(0, 3, 0, 0));
        assert_eq!(manifest_for(&signing, "1.0.0.30", b"abc").verify(&public).unwrap(), Version(1, 0, 0, 30));
        assert!(manifest_for(&signing, "1.0.0.0", b"abc").verify(&public).is_err(), "it has one spelling");
        // It survives the trip through JSON.
        let text = serde_json::to_vec(&manifest).unwrap();
        assert_eq!(Manifest::parse(&text).unwrap(), manifest);
    }

    #[test]
    fn a_manifest_signed_with_another_key_is_refused() {
        let (signing, _) = test_key();
        let manifest = manifest_for(&signing, "0.3.0", b"abc");
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let other_public = base64::engine::general_purpose::STANDARD.encode(other.verifying_key().to_bytes());
        let error = manifest.verify(&other_public).unwrap_err().to_string();
        assert!(error.contains("signature does not match"), "{error}");
        // The real key did not sign the test manifest either.
        assert!(manifest.verify(PUBLIC_KEY).is_err());
    }

    #[test]
    fn any_changed_value_breaks_the_signature() {
        let (signing, public) = test_key();
        let good = manifest_for(&signing, "0.3.0", b"abc");

        let mut version = good.clone();
        version.version = "0.4.0".into();
        version.installer.name = "DCMM-0.4.0-setup.exe".into();
        version.installer.url = format!("{DOWNLOAD_PREFIX}DCMM-0.4.0-setup.exe");
        assert!(version.verify(&public).is_err(), "another version");

        let mut size = good.clone();
        size.installer.size += 1;
        assert!(size.verify(&public).is_err(), "another size");

        let mut hash = good.clone();
        hash.installer.sha256 = "0".repeat(64);
        assert!(hash.verify(&public).is_err(), "another checksum");

        let mut signature = good.clone();
        signature.signature = "AAAA".into();
        assert!(signature.verify(&public).is_err(), "a short signature");

        // Notes are not signed and may change.
        let mut notes = good.clone();
        notes.notes = "Something else".into();
        assert!(notes.verify(&public).is_ok());
    }

    #[test]
    fn the_installer_must_lie_at_the_published_location() {
        let (signing, public) = test_key();
        let good = manifest_for(&signing, "0.3.0", b"abc");
        for url in [
            "https://example.com/DCMM-0.3.0-setup.exe",
            "http://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/DCMM-0.3.0-setup.exe",
            "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/../main/DCMM-0.3.0-setup.exe",
            "https://raw.githubusercontent.com/SOMEONE/dcmm/updates/DCMM-0.3.0-setup.exe",
            "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/DCMM-0.3.0-setup.exe?x=1",
        ] {
            let mut bad = good.clone();
            bad.installer.url = url.into();
            let error = bad.verify(&public).unwrap_err().to_string();
            assert!(error.contains("not the published location"), "{url}: {error}");
        }
        let mut name = good.clone();
        name.installer.name = "..\\evil.exe".into();
        assert!(name.verify(&public).is_err());
    }

    #[test]
    fn malformed_manifests_are_refused() {
        let (signing, public) = test_key();
        let good = manifest_for(&signing, "0.3.0", b"abc");

        let mut zero = good.clone();
        zero.installer.size = 0;
        assert!(zero.verify(&public).is_err());

        let mut huge = good.clone();
        huge.installer.size = MAX_INSTALLER_BYTES + 1;
        assert!(huge.verify(&public).is_err());

        let mut upper = good.clone();
        upper.installer.sha256 = upper.installer.sha256.to_uppercase();
        assert!(upper.verify(&public).is_err());

        let mut prefixed = good.clone();
        prefixed.version = "v0.3.0".into();
        assert!(prefixed.verify(&public).is_err(), "v0.3.0 is not the canonical spelling");

        assert!(Manifest::parse(b"not json").is_err());
        assert!(Manifest::parse(b"{}").is_err());
        assert!(Manifest::parse(&vec![b' '; MAX_MANIFEST_BYTES + 1]).is_err());
    }

    #[test]
    fn files_are_checked_by_size_and_checksum() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.bin");
        fs::write(&path, b"hello").unwrap();
        let (hash, size) = hash_file(&path).unwrap();
        assert_eq!(size, 5);
        assert_eq!(hash, "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
        check_file(&path, &hash, 5).unwrap();
        assert!(check_file(&path, &hash, 6).is_err());
        assert!(check_file(&path, &"0".repeat(64), 5).is_err());
        assert!(check_file(&tmp.path().join("missing"), &hash, 5).is_err());
    }

    /// Checks a release folder made by `packaging/release/make-update.sh`
    /// with the real key and rules, before it is published:
    /// `DCMM_VERIFY_UPDATE=<folder> cargo test -p dcmm-core published_update`.
    /// Without the variable there is nothing to check.
    #[test]
    fn published_update_is_acceptable() {
        let Some(dir) = std::env::var_os("DCMM_VERIFY_UPDATE").map(PathBuf::from) else {
            return;
        };
        let mut checked = 0;
        for name in ["channels/experimental.json", "channels/stable.json", "latest.json", "stable.json"] {
            let Ok(bytes) = fs::read(dir.join(name)) else { continue };
            let manifest = Manifest::parse(&bytes).unwrap_or_else(|e| panic!("{name} parses: {e}"));
            let version = manifest.verify(PUBLIC_KEY).unwrap_or_else(|e| panic!("{name} is signed with the built-in key: {e}"));
            check_file(&dir.join(&manifest.installer.name), &manifest.installer.sha256, manifest.installer.size)
                .unwrap_or_else(|e| panic!("the installer matches {name}: {e}"));
            println!("{name}: release {version} in {} is acceptable", dir.display());
            match manifest.server(PUBLIC_KEY).unwrap_or_else(|e| panic!("{name} names a server that would be refused: {e}")) {
                Some(url) => println!("{name}: DCMM's server is at {url:?}"),
                None => println!("{name}: nothing about DCMM's server"),
            }
            checked += 1;
        }
        assert!(checked > 0, "{} has no version file", dir.display());
    }

    #[test]
    fn versions_from_before_are_known_by_todays_numbers() {
        for (old, now) in [("1.28.0", "1.0.0.28"), ("1.1.0", "1.0.0.1"), ("1.30.0", "1.0.0.30"), ("1.0.0", "1.0.0"), ("1.100.0", "1.0.1"), ("1.1000.0", "1.1.0"), ("1.2119.0", "1.2.1.19"), ("0.99.0", "0.99.0")] {
            assert_eq!(Version::parse(old).unwrap().counted_today().to_string(), now, "{old}");
        }
    }

    /// The record as a copy with the old numbers left it.
    fn by_an_old_copy(dir: &Path, attempts: u32, from: &str) {
        let path = dir.join(PENDING_FILE);
        let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        record.as_object_mut().unwrap().remove("counting");
        record["attempts"] = attempts.into();
        record["fromVersion"] = from.into();
        fs::write(&path, record.to_string()).unwrap();
    }

    #[test]
    fn a_copy_with_the_old_numbers_comes_over() {
        let (signing, public) = test_key();
        // 1.28.0 found the installer of 1.0.0.30 as 1.30.0, and that ran.
        let (_tmp, dir) = pending_dir(&signing, "1.30.0");
        by_an_old_copy(&dir, 1, "1.28.0");
        let finished = |version: &str, from: &str| StartAction::Finished { version: version.into(), from_version: from.into() };
        assert_eq!(on_start(&dir, "1.0.0.30", &public, Channel::Experimental), finished("1.0.0.30", "1.0.0.28"));
        assert!(!dir.exists());
        // It had fetched an older one, and 1.0.0.30 was installed by hand: that one is not put back.
        let (_tmp, dir) = pending_dir(&signing, "1.28.0");
        by_an_old_copy(&dir, 0, "");
        assert_eq!(on_start(&dir, "1.0.0.30", &public, Channel::Experimental), finished("1.0.0.28", ""));
        // The next Stable version, as an old copy knows it.
        let (_tmp, dir) = pending_dir(&signing, "1.1000.0");
        by_an_old_copy(&dir, 0, "");
        assert_eq!(on_start(&dir, "1.0.0.31", &public, Channel::Experimental), StartAction::Install { version: "1.1.0".into(), installer: dir.join("DCMM-1.1000.0-setup.exe") });
        // From now on numbers mean what they say.
        let (_tmp, dir) = pending_dir(&signing, "1.1.0");
        assert_eq!(on_start(&dir, "1.0.0.31", &public, Channel::Experimental), StartAction::Install { version: "1.1.0".into(), installer: dir.join("DCMM-1.1.0-setup.exe") });
        assert_eq!(on_start(&dir, "1.1.0", &public, Channel::Experimental), finished("1.1.0", "1.0.0.31"));
    }

    #[test]
    fn nothing_waiting_means_nothing_happens() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("updates");
        let (_, public) = test_key();
        assert_eq!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Nothing);
        assert!(!dir.exists());
        // A partial download without a record is swept away.
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("DCMM-0.3.0-setup.exe.part"), b"half").unwrap();
        assert_eq!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Nothing);
        assert!(!dir.exists());
    }

    #[test]
    fn a_newer_download_is_installed_and_the_attempt_is_counted() {
        let (signing, public) = test_key();
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        let action = on_start(&dir, "0.2.0", &public, Channel::Experimental);
        assert_eq!(
            action,
            StartAction::Install {
                version: "0.3.0".into(),
                installer: dir.join("DCMM-0.3.0-setup.exe"),
            }
        );
        let stored = Pending::load(&dir).unwrap().unwrap();
        assert_eq!(stored.attempts, 1);
        assert_eq!(stored.from_version, "0.2.0");
    }

    #[test]
    fn an_experimental_version_is_dropped_when_stable_is_chosen() {
        let (signing, public) = test_key();
        // Fetched for Experimental, then Stable was chosen: not installed, and no
        // word about it either.
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        assert_eq!(on_start(&dir, "0.2.0", &public, Channel::Stable), StartAction::Nothing);
        assert!(!dir.exists());
        // What is Stable is right for both.
        for channel in [Channel::Stable, Channel::Experimental] {
            let (_tmp, dir) = pending_dir(&signing, "0.3.0");
            let mut pending = Pending::load(&dir).unwrap().unwrap();
            pending.channel = Channel::Stable;
            pending.save(&dir).unwrap();
            assert_eq!(drop_foreign(&dir, channel), None);
            assert!(matches!(on_start(&dir, "0.2.0", &public, channel), StartAction::Install { .. }), "{channel}");
        }
        // An update that went through is reported in either channel.
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Install { .. }));
        assert!(matches!(on_start(&dir, "0.3.0", &public, Channel::Stable), StartAction::Finished { .. }));
        // A record from before 0.99.0 does not name a channel: it was every version.
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        let path = dir.join(PENDING_FILE);
        let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("channel");
        fs::write(&path, old.to_string()).unwrap();
        assert_eq!(Pending::load(&dir).unwrap().unwrap().channel, Channel::Experimental);
        assert_eq!(drop_foreign(&dir, Channel::Stable).as_deref(), Some("0.3.0"));
        assert_eq!(drop_foreign(&dir, Channel::Stable), None, "nothing is left to drop");
    }

    #[test]
    fn after_the_update_the_leftovers_are_removed() {
        let (signing, public) = test_key();
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Install { .. }));
        // The installer ran; the new version starts.
        assert_eq!(
            on_start(&dir, "0.3.0", &public, Channel::Experimental),
            StartAction::Finished {
                version: "0.3.0".into(),
                from_version: "0.2.0".into(),
            }
        );
        assert!(!dir.exists());
        assert_eq!(on_start(&dir, "0.3.0", &public, Channel::Experimental), StartAction::Nothing);
    }

    #[test]
    fn a_failing_installer_is_not_started_forever() {
        let (signing, public) = test_key();
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        for _ in 0..MAX_INSTALL_ATTEMPTS {
            assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Install { .. }));
        }
        let action = on_start(&dir, "0.2.0", &public, Channel::Experimental);
        assert!(matches!(action, StartAction::GaveUp { ref version, .. } if version == "0.3.0"), "{action:?}");
        assert!(!dir.exists(), "the download is dropped so it can be fetched again later");
        assert_eq!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Nothing);
    }

    #[test]
    fn an_older_or_equal_download_is_never_installed() {
        let (signing, public) = test_key();
        let (_tmp, dir) = pending_dir(&signing, "0.2.0");
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Finished { .. }));
        let (_tmp, dir) = pending_dir(&signing, "0.1.0");
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Finished { .. }));
        assert!(!dir.exists());
    }

    #[test]
    fn a_tampered_download_is_dropped() {
        let (signing, public) = test_key();

        // The file was changed after the download.
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        fs::write(dir.join("DCMM-0.3.0-setup.exe"), b"something else!").unwrap();
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::GaveUp { .. }));
        assert!(!dir.exists());

        // The record points at another file.
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        let mut pending = Pending::load(&dir).unwrap().unwrap();
        pending.file = "..\\..\\evil.exe".into();
        pending.save(&dir).unwrap();
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::GaveUp { .. }));

        // The record claims a higher version than was signed.
        let (_tmp, dir) = pending_dir(&signing, "0.3.0");
        let mut pending = Pending::load(&dir).unwrap().unwrap();
        pending.version = "9.0.0".into();
        pending.file = "DCMM-9.0.0-setup.exe".into();
        fs::rename(dir.join("DCMM-0.3.0-setup.exe"), dir.join("DCMM-9.0.0-setup.exe")).unwrap();
        pending.save(&dir).unwrap();
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::GaveUp { .. }));

        // Signed with a key the program does not trust.
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let (_tmp, dir) = pending_dir(&other, "0.3.0");
        assert!(matches!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::GaveUp { .. }));

        // An unreadable record.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("updates");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(PENDING_FILE), b"{ not json").unwrap();
        assert_eq!(on_start(&dir, "0.2.0", &public, Channel::Experimental), StartAction::Nothing);
    }
}
