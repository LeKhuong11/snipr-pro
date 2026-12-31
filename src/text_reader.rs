//! Reads the text of a picture and copies it, with a card that shows every step.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use crate::image::Image;
use crate::ocr::engine::{self, Failure};
use crate::ocr::reading::Reading;
use crate::ocr::{Language, files};
use crate::platform::d2d::Graphics;
use crate::platform::desktop::Monitor;
use crate::platform::window::WindowRef;
use crate::platform::{Result, clipboard};
use crate::task::Task;
use crate::ui::text_card::{Choice, Content, TextCard};

const FIRST_LANGUAGES: [Language; 2] = [Language::Vietnamese, Language::English];

#[derive(Clone)]
pub struct Picture {
    pub image: Rc<Image>,
    /// Where its cards are shown.
    pub monitor: Monitor,
}

/// `None` when the engine is missing or damaged.
type Answer = Option<(std::result::Result<Reading, Failure>, Vec<Language>)>;

enum Step {
    /// The card says it all, or waits for the user.
    Shown,
    Downloading,
    Reading(Task<Answer>),
}

/// The picture that is worked on. Dropping it closes its card and makes sure that
/// its text is not copied any more.
struct Job {
    picture: Picture,
    card: TextCard,
    step: Step,
}

impl Job {
    /// A closed card is not told about anything, even if the app does not know yet
    /// that it is closed.
    fn answer(&self) -> Option<Answer> {
        match &self.step {
            Step::Reading(task) if self.is_open() => task.take(),
            _ => None,
        }
    }

    fn waits_for_download(&self) -> bool {
        matches!(self.step, Step::Downloading) && self.is_open()
    }

    fn is_open(&self) -> bool {
        self.card.choice().is_none()
    }
}

struct Download {
    languages: Vec<Language>,
    progress: Arc<AtomicU32>,
    task: Task<Result<()>>,
}

pub struct TextReader {
    graphics: Rc<Graphics>,
    /// The app's main window.
    owner: WindowRef,
    job: RefCell<Option<Job>>,
    /// Goes on without a job, so that the files are there the next time.
    download: RefCell<Option<Download>>,
}

impl TextReader {
    pub fn new(graphics: Rc<Graphics>, owner: WindowRef) -> Self {
        Self {
            graphics,
            owner,
            job: RefCell::default(),
            download: RefCell::default(),
        }
    }

    /// Replaces the picture that is worked on, if there is one.
    pub fn read(&self, picture: Picture) -> Result<()> {
        let Some(folder) = files::folder() else {
            return self.show(picture, Content::ReadFailed, Step::Shown);
        };
        if files::installed(&folder).is_empty() {
            return self.offer_languages(picture);
        }
        // The other thread needs an image of its own.
        let image = Image::clone(&picture.image);
        let task = Task::start(self.owner.waker(), move |is_wanted| {
            // Checked again, right before the engine runs.
            let languages = files::installed(&folder);
            let is_ready = !languages.is_empty();
            is_ready.then(|| {
                let result = engine::read(&folder, &image, &languages, is_wanted);
                (result, languages)
            })
        });
        self.show(picture, Content::Reading, Step::Reading(task))
    }

    /// Closes the card and forgets the picture. Returns whether there was one.
    pub fn cancel(&self) -> bool {
        self.job.take().is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.job.borrow().is_some()
    }

    /// Goes on with whatever is done on the other threads.
    pub fn take_results(&self) -> Result<()> {
        self.finish_download()?;
        self.finish_reading()
    }

    /// Does what the user picked on the card, if `closed` is one of these. Returns
    /// the picture when it should be opened.
    pub fn card_closed(&self, closed: WindowRef) -> Result<Option<Picture>> {
        let job = self.job.borrow_mut().take_if(|job| job.card.is(closed));
        let Some(Job { picture, card, .. }) = job else {
            return Ok(None);
        };
        match card.choice() {
            Some(Choice::Download(languages)) => self.download(picture, languages)?,
            Some(Choice::Retry) => self.read(picture)?,
            Some(Choice::AddLanguages) => self.offer_languages(picture)?,
            Some(Choice::Edit) => return Ok(Some(picture)),
            Some(Choice::Close) | None => {}
        }
        Ok(None)
    }

    fn show(&self, picture: Picture, content: Content, step: Step) -> Result<()> {
        // Closed only once the new card covers it.
        let _old = self.job.take();
        let graphics = self.graphics.clone();
        let card = TextCard::show(graphics, self.owner, content, &picture.monitor)?;
        self.job.replace(Some(Job {
            picture,
            card,
            step,
        }));
        Ok(())
    }

    /// Lets the user choose what to download, unless a download is running already.
    fn offer_languages(&self, picture: Picture) -> Result<()> {
        let running = self.download.borrow().as_ref().map(|d| d.progress.clone());
        if let Some(progress) = running {
            return self.show(picture, Content::Downloading(progress), Step::Downloading);
        }
        let Some(folder) = files::folder() else {
            return self.show(picture, Content::ReadFailed, Step::Shown);
        };
        self.show(picture, language_choices(&folder), Step::Shown)
    }

    fn download(&self, picture: Picture, languages: Vec<Language>) -> Result<()> {
        let Some(folder) = files::folder() else {
            return self.show(picture, Content::ReadFailed, Step::Shown);
        };
        let progress = Arc::new(AtomicU32::new(0));
        let task = {
            let (languages, progress) = (languages.clone(), progress.clone());
            Task::start(self.owner.waker(), move |_| {
                files::install(&folder, &languages, &progress)
            })
        };
        self.download.replace(Some(Download {
            languages,
            progress: progress.clone(),
            task,
        }));
        self.show(picture, Content::Downloading(progress), Step::Downloading)
    }

    fn finish_download(&self) -> Result<()> {
        let mut result = None;
        let download = self.download.borrow_mut().take_if(|download| {
            result = download.task.take();
            result.is_some()
        });
        let (Some(download), Some(result)) = (download, result) else {
            return Ok(());
        };
        let waiting = self
            .job
            .borrow_mut()
            .take_if(|job| job.waits_for_download());
        // Nobody waits for it after the card was closed.
        let Some(job) = waiting else { return Ok(()) };
        match result {
            Ok(()) => self.read(job.picture.clone()),
            Err(_) => {
                let content = Content::DownloadFailed(download.languages);
                self.show(job.picture.clone(), content, Step::Shown)
            }
        }
    }

    fn finish_reading(&self) -> Result<()> {
        let mut answer = None;
        let job = self.job.borrow_mut().take_if(|job| {
            answer = job.answer();
            answer.is_some()
        });
        let (Some(job), Some(answer)) = (job, answer) else {
            return Ok(());
        };
        let Some((result, languages)) = answer else {
            return self.offer_languages(job.picture.clone());
        };
        let (text, content) = after_reading(result, languages);
        if let Some(text) = text {
            clipboard::write_captured_text(self.owner, &text)?;
        }
        self.show(job.picture.clone(), content, Step::Shown)
    }
}

/// What to copy, and what to tell the user.
fn after_reading(
    result: std::result::Result<Reading, Failure>,
    languages: Vec<Language>,
) -> (Option<String>, Content) {
    match result {
        Ok(reading) if reading.is_empty() => (None, Content::NothingFound),
        Ok(reading) => {
            let text = reading.text();
            (Some(text.clone()), Content::Copied { text, languages })
        }
        Err(Failure::TooLarge) => (None, Content::TooLarge),
        Err(Failure::Engine) => (None, Content::ReadFailed),
    }
}

fn language_choices(folder: &Path) -> Content {
    let installed = files::installed(folder);
    let engine_size = files::download_size(folder, &[]);
    let offered = offered_languages(&installed, &files::present(folder));
    let with_size = |(language, is_ticked)| {
        let size = files::download_size(folder, &[language]) - engine_size;
        (language, size, is_ticked)
    };
    Content::Languages {
        is_first: installed.is_empty(),
        engine_size,
        choices: offered.into_iter().map(with_size).collect(),
    }
}

/// The languages to choose from, and whether they start out ticked. `present` are
/// those whose data is there, even if the engine is not.
fn offered_languages(installed: &[Language], present: &[Language]) -> Vec<(Language, bool)> {
    let mut offered = Language::ALL.to_vec();
    if !installed.is_empty() {
        offered.retain(|language| !installed.contains(language));
        return offered
            .into_iter()
            .map(|language| (language, true))
            .collect();
    }
    let ticked = if present.is_empty() {
        &FIRST_LANGUAGES
    } else {
        present
    };
    let with_tick = |language| (language, ticked.contains(&language));
    offered.into_iter().map(with_tick).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [Language; 1] = [Language::English];

    #[test]
    fn only_found_text_reaches_the_clipboard() {
        let reading = |words: &str| {
            let mut tsv = String::from("header\n");
            for (i, word) in words.split_whitespace().enumerate() {
                let left = 10 + i * 60;
                tsv += &format!("5\t1\t1\t1\t1\t{i}\t{left}\t10\t50\t20\t95\t{word}\n");
            }
            Ok(Reading::parse(&tsv, 1, 30.0))
        };
        let (text, content) = after_reading(reading("Hello there"), LANGUAGES.to_vec());
        assert_eq!(text.as_deref(), Some("Hello there"));
        assert!(matches!(content, Content::Copied { text, .. } if text == "Hello there"));

        let (text, content) = after_reading(reading(""), LANGUAGES.to_vec());
        assert!(text.is_none() && matches!(content, Content::NothingFound));
        let (text, content) = after_reading(Err(Failure::TooLarge), LANGUAGES.to_vec());
        assert!(text.is_none() && matches!(content, Content::TooLarge));
        let (text, content) = after_reading(Err(Failure::Engine), LANGUAGES.to_vec());
        assert!(text.is_none() && matches!(content, Content::ReadFailed));
    }

    #[test]
    fn the_first_time_offers_all_languages() {
        let ticked = |installed: &[Language], present: &[Language]| {
            let offered = offered_languages(installed, present);
            offered
                .into_iter()
                .map(|(language, is_ticked)| (language.code(), is_ticked))
                .collect::<Vec<_>>()
        };
        use Language::*;
        assert_eq!(
            ticked(&[], &[]),
            [("vie", true), ("eng", true), ("jpn", false)]
        );
        // Only the engine is missing or was replaced by a newer one.
        assert_eq!(
            ticked(&[], &[Japanese]),
            [("vie", false), ("eng", false), ("jpn", true)]
        );
        assert_eq!(
            ticked(&[Vietnamese], &[Vietnamese]),
            [("eng", true), ("jpn", true)]
        );
    }
}
