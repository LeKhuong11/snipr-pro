//! Finds newer releases, and installs one when the user asks for it.
//!
//! A release has a file `update.txt` next to the exe, made by `scripts/release.ps1`:
//! the version, the SHA-256 of the exe, and a signature over those two lines. An
//! exe that was not signed with the author's key is never offered or installed, not
//! even when someone else gets hold of the GitHub account.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{fs, io, thread};

use crate::config::behavior::UPDATE_INTERVAL;
use crate::platform::window::UpdateSender;
use crate::platform::{Result, crypto, http};
use crate::settings;

const HOST: &str = "github.com";
const MANIFEST_PATH: &str = "/LeKhuong11/snipr-pro/releases/latest/download/update.txt";
const EXE_PATH: &str = "/LeKhuong11/snipr-pro/releases/latest/download/snipr-pro.exe";
const MAX_MANIFEST: usize = 4 * 1024;
const MAX_EXE: usize = 32 * 1024 * 1024;
const PUBLIC_KEY: &[u8] = include_bytes!("update.pub");

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/LeKhuong11/snipr-pro/releases";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    exe_hash: Vec<u8>,
}

#[derive(Clone, Default)]
pub enum State {
    #[default]
    UpToDate,
    Available(Release),
    Installing,
    /// The new version runs from the next start on.
    Installed,
    /// Can be tried again.
    Failed(Release),
}

/// Network work happens on other threads; the app is told about every new state.
pub struct Updater {
    state: Arc<Mutex<State>>,
    sender: UpdateSender,
    /// Makes the thread started by `watch` check without waiting any longer.
    wake: Option<Sender<()>>,
}

impl Updater {
    pub fn new(sender: UpdateSender) -> Self {
        Self {
            state: Arc::default(),
            sender,
            wake: None,
        }
    }

    /// Checks at startup and periodically while the app runs.
    pub fn watch(&mut self) {
        if let Ok(exe) = std::env::current_exe() {
            // Left by the last update. May still be in use right after it.
            let _ = fs::remove_file(with_suffix(&exe, ".old"));
        }
        let (state, sender) = (self.state.clone(), self.sender);
        let (wake, woken) = mpsc::channel();
        self.wake = Some(wake);
        thread::spawn(move || {
            loop {
                if settings::load().check_updates
                    && let Ok(Some(release)) = check()
                {
                    let mut state = lock(&state);
                    if !matches!(*state, State::Installing | State::Installed) {
                        *state = State::Available(release);
                        sender.send();
                    }
                }
                if let Err(RecvTimeoutError::Disconnected) = woken.recv_timeout(UPDATE_INTERVAL) {
                    return;
                }
            }
        });
    }

    /// Checks right away, if the settings allow it.
    pub fn check_now(&self) {
        if let Some(wake) = &self.wake {
            let _ = wake.send(());
        }
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    /// The release the user can install now.
    pub fn available(&self) -> Option<Release> {
        match self.state() {
            State::Available(release) | State::Failed(release) => Some(release),
            _ => None,
        }
    }

    pub fn install(&self, release: Release) {
        *lock(&self.state) = State::Installing;
        let (state, sender) = (self.state.clone(), self.sender);
        thread::spawn(move || {
            let new = match download_and_install(&release) {
                Ok(()) => State::Installed,
                Err(_) => State::Failed(release),
            };
            *lock(&state) = new;
            sender.send();
        });
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn check() -> Result<Option<Release>> {
    let manifest = http::get(HOST, MANIFEST_PATH, MAX_MANIFEST)?;
    Ok(newer_release(&String::from_utf8_lossy(&manifest), VERSION))
}

fn download_and_install(release: &Release) -> Result<()> {
    let new = http::get(HOST, EXE_PATH, MAX_EXE)?;
    if crypto::sha256(&new)?[..] != release.exe_hash {
        return Err(io::Error::from(io::ErrorKind::InvalidData).into());
    }
    install(&std::env::current_exe()?, &new)?;
    Ok(())
}

/// The release a manifest describes, if it is genuine and newer than `current`. An older one could bring back a version with known flaws.
fn newer_release(manifest: &str, current: &str) -> Option<Release> {
    let mut lines = manifest.lines();
    let (version, hash, signature) = (lines.next()?, lines.next()?, lines.next()?);
    let signed = format!("{version}\n{hash}");
    crypto::verify(PUBLIC_KEY, signed.as_bytes(), &from_hex(signature)?).ok()?;
    if parse_version(version)? <= parse_version(current)? {
        return None;
    }
    Some(Release {
        version: version.into(),
        exe_hash: from_hex(hash)?,
    })
}

fn parse_version(text: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = text.split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u32>> = text.chars().map(|c| c.to_digit(16)).collect();
    let digits = digits?;
    let (pairs, rest) = digits.as_chunks::<2>();
    let bytes = pairs.iter().map(|[high, low]| (high * 16 + low) as u8);
    rest.is_empty().then(|| bytes.collect())
}

/// Windows lets a running exe be renamed, but not overwritten.
fn install(exe: &Path, new: &[u8]) -> io::Result<()> {
    let (waiting, old) = (with_suffix(exe, ".new"), with_suffix(exe, ".old"));
    fs::write(&waiting, new)?;
    fs::rename(exe, &old)?;
    fs::rename(&waiting, exe).inspect_err(|_| {
        let _ = fs::rename(&old, exe);
    })
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signed with the real key; far older than any release.
    const GENUINE: &str = include_str!("update_test.txt");

    #[test]
    fn a_genuine_newer_version_is_accepted() {
        let release = newer_release(GENUINE, "0.0.0").unwrap();
        assert_eq!(release.version, "0.0.1");
        assert_eq!(release.exe_hash, crypto::sha256(b"test").unwrap());
    }

    #[test]
    fn the_same_or_an_older_version_is_ignored() {
        assert_eq!(newer_release(GENUINE, "0.0.1"), None);
        assert_eq!(newer_release(GENUINE, VERSION), None);
    }

    #[test]
    fn a_changed_manifest_is_rejected() {
        let lines: Vec<&str> = GENUINE.lines().collect();
        let [version, hash, signature] = lines[..] else {
            panic!("three lines expected");
        };
        let other_hash = "0".repeat(64);
        let other_signature = "1".repeat(128);
        for forged in [
            format!("9.9.9\n{hash}\n{signature}"),
            format!("{version}\n{other_hash}\n{signature}"),
            format!("{version}\n{hash}\n{other_signature}"),
            format!("{version}\n{hash}\n"),
            format!("{version}\n{hash}"),
            "Not Found".into(),
            String::new(),
        ] {
            assert_eq!(newer_release(&forged, "0.0.0"), None, "{forged}");
        }
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(parse_version("1.10.0") > parse_version("1.9.9"));
        for wrong in ["", "1.0", "1.0.0.0", "v1.0.0", "1.0.x"] {
            assert_eq!(parse_version(wrong), None);
        }
    }

    #[test]
    fn installing_keeps_the_previous_exe_beside_the_new_one() {
        let folder = std::env::temp_dir().join("snipr-pro-test-update");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("app.exe");
        fs::write(&exe, "1").unwrap();
        install(&exe, b"2").unwrap();
        install(&exe, b"3").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"3");
        assert_eq!(fs::read(folder.join("app.exe.old")).unwrap(), b"2");
        assert!(!folder.join("app.exe.new").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
