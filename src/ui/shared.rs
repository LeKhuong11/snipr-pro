//! What the app and its windows share.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use crate::config::colors::COLORS;
use crate::config::layout::annotation::WIDTHS;
use crate::document::Document;
use crate::geometry::Point;
use crate::image::Image;
use crate::ocr::Language;
use crate::ocr::download::Download;
use crate::platform::window::WindowRef;
use crate::settings::{self, Settings};

/// Something a window asks the app to do.
pub enum Request {
    /// Open another editor.
    Edit(Document),
    /// Pin an image to the screen, centered on this point.
    Pin(Rc<Image>, Point),
    /// Put a document back into the list of recent images.
    Keep(Document),
}

pub struct Shared {
    /// The app's main window, told about requests and closed windows.
    owner: WindowRef,
    requests: RefCell<Vec<Request>>,
    settings: Cell<Settings>,
    /// The last download of files for reading text.
    download: RefCell<Option<Arc<Download>>>,
}

impl Shared {
    pub fn new(owner: WindowRef, mut settings: Settings) -> Self {
        // The file may have been edited by hand.
        settings.color = settings.color.min(COLORS.len() - 1);
        settings.width = settings.width.min(WIDTHS.len() - 1);
        Self {
            owner,
            requests: RefCell::default(),
            settings: Cell::new(settings),
            download: RefCell::default(),
        }
    }

    pub fn request(&self, request: Request) {
        self.requests.borrow_mut().push(request);
        self.notify();
    }

    pub fn take_requests(&self) -> Vec<Request> {
        self.requests.take()
    }

    /// Lets the app know that a window was closed.
    pub fn notify(&self) {
        self.owner.post_windows_changed();
    }

    pub fn running_download(&self) -> Option<Arc<Download>> {
        let download = self.download.borrow().clone();
        download.filter(|download| download.result().is_none())
    }

    /// Does nothing while another download is running.
    pub fn download(&self, folder: PathBuf, languages: Vec<Language>) {
        if self.running_download().is_none() {
            let download = Download::start(folder, languages);
            self.download.replace(Some(download));
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.get()
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut new = self.settings.get();
        change(&mut new);
        if new != self.settings.replace(new) {
            settings::save(new);
        }
    }
}
