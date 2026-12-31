//! A download that all windows can follow, so that it never runs twice at once.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;

use super::{Language, files};
use crate::platform::Result;

pub struct Download {
    pub languages: Vec<Language>,
    progress: AtomicU32,
    succeeded: OnceLock<bool>,
}

impl Download {
    /// It runs to its end even when nobody follows it any more, so that the files
    /// are there the next time.
    pub fn start(folder: PathBuf, languages: Vec<Language>) -> Arc<Self> {
        Self::start_with(languages, move |languages, progress| {
            files::install(&folder, languages, progress)
        })
    }

    pub fn start_with(
        languages: Vec<Language>,
        install: impl FnOnce(&[Language], &AtomicU32) -> Result<()> + Send + 'static,
    ) -> Arc<Self> {
        let download = Arc::new(Self {
            languages,
            progress: AtomicU32::new(0),
            succeeded: OnceLock::new(),
        });
        let running = download.clone();
        thread::spawn(move || {
            let result = install(&running.languages, &running.progress);
            let _ = running.succeeded.set(result.is_ok());
        });
        download
    }

    /// From 0 to 100.
    pub fn percent(&self) -> u32 {
        self.progress.load(Ordering::Relaxed)
    }

    /// Whether it succeeded. `None` while it is running.
    pub fn result(&self) -> Option<bool> {
        self.succeeded.get().copied()
    }
}
