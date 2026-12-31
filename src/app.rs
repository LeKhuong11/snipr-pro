//! Connects hotkeys and the tray to the capture flow.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::document::Document;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::d2d::Graphics;
use crate::platform::desktop::Monitor;
use crate::platform::tray::{MenuItem, Tray};
use crate::platform::window::{self, Event, Kind, Window, WindowRef};
use crate::platform::{Result, autostart, capture, clipboard, desktop, hotkey, installed, process};
use crate::recent::Recent;
use crate::selection::Outcome;
use crate::settings;
use crate::stitch::Stitch;
use crate::text_reader::{Picture, TextReader};
use crate::ui::editor::Editor;
use crate::ui::overlay::{self, Overlay, Snapshot};
use crate::ui::pin::Pin;
use crate::ui::popup::{Next, Popup};
use crate::ui::scroll_capture;
use crate::ui::shared::{Request, Shared};
use crate::ui::update_card::{Choice, Content, UpdateCard};
use crate::update::{self, State, Updater};

const MENU_CAPTURE: usize = 1;
const MENU_EDIT: usize = 2;
const MENU_AUTOSTART: usize = 3;
const MENU_PRINT_SCREEN: usize = 4;
const MENU_CHECK_UPDATES: usize = 5;
const MENU_UPDATE: usize = 6;
const MENU_VERSION: usize = 7;
const MENU_QUIT: usize = 8;
/// The newest recent image; the others follow.
const MENU_FIRST_RECENT: usize = 100;
const RUNNING: &str = "Đang chạy nền. Bấm Win+Shift+S để chụp.";
const PRINT_SCREEN_TAKEN: &str = "Phím PrtScn đang bị app khác dùng.";
const QUIT_QUESTION: &str = "Có ảnh đã sửa nhưng chưa copy hoặc lưu. Vẫn thoát?";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Quit,
    /// A new version was installed and should take over.
    Restart,
}

struct App {
    graphics: Rc<Graphics>,
    tray: Tray,
    popup: RefCell<Option<Popup>>,
    update_card: RefCell<Option<UpdateCard>>,
    text_reader: TextReader,
    editors: RefCell<Vec<Editor>>,
    pins: RefCell<Vec<Pin>>,
    recent: RefCell<Recent>,
    shared: Rc<Shared>,
    updater: Updater,
    end: Cell<End>,
}

impl App {
    fn new(
        graphics: Rc<Graphics>,
        window: WindowRef,
        tray: Tray,
        shared: Rc<Shared>,
        updater: Updater,
    ) -> Self {
        Self {
            text_reader: TextReader::new(graphics.clone(), window),
            graphics,
            tray,
            popup: RefCell::default(),
            update_card: RefCell::default(),
            editors: RefCell::default(),
            pins: RefCell::default(),
            recent: RefCell::default(),
            shared,
            updater,
            end: Cell::new(End::Quit),
        }
    }
}

/// Runs until the user quits from the tray. `is_updated` on the first start of a
/// version that was installed from within the app.
pub fn run(is_updated: bool) -> Result<End> {
    let graphics = Rc::new(Graphics::new()?);
    let app: Rc<RefCell<Option<App>>> = Rc::default();
    let handler_app = app.clone();
    let window = Window::new(Kind::Hidden, Rect::default(), move |window, event| {
        if let Some(app) = &*handler_app.borrow() {
            app.on(window, event);
        }
    })?;
    overlay::warm_up(&graphics, window.handle())?;
    let tray = Tray::new(window.handle())?;
    hotkey::take_over_win_shift_s(window.handle())?;
    let shared = Rc::new(Shared::new(window.handle(), settings::load()));
    let is_taken =
        shared.settings().print_screen && hotkey::register_print_screen(window.handle()).is_err();
    // The app has no window, so without a message it looks like nothing started.
    if is_taken {
        tray.notify(&format!("{RUNNING} {PRINT_SCREEN_TAKEN}"));
    } else if !is_updated {
        tray.notify(RUNNING);
    }
    let mut updater = Updater::new(window.handle().waker());
    updater.watch();
    let new = App::new(graphics, window.handle(), tray, shared, updater);
    if is_updated {
        // Only the number shown in Windows Settings depends on it.
        let _ = installed::show_version(update::VERSION);
        new.show_card(window.handle(), &Content::Updated);
        new.arrange_card();
    }
    *app.borrow_mut() = Some(new);
    window::pump_until(|| false);
    // Removes the tray icon while the window still exists.
    let app = app.borrow_mut().take();
    Ok(app.map_or(End::Quit, |app| app.end.get()))
}

impl App {
    /// Runs inside the window's handler, which stays borrowed for the whole
    /// capture. A second hotkey press meanwhile is therefore ignored.
    fn on(&self, window: WindowRef, event: Event) {
        self.handle(window, event);
        if self.updater.take_change() {
            self.show_update_state(window);
        }
        // Like the updater's, its messages are lost while the app is busy.
        self.report_reading(self.text_reader.take_results());
        self.arrange_card();
    }

    fn handle(&self, window: WindowRef, event: Event) {
        match event {
            Event::CaptureHotkey | Event::TrayClick => self.capture(window),
            Event::TrayMenu => self.show_menu(window),
            Event::TaskbarCreated => self.tray.add(),
            Event::LaunchedAgain => self.tray.notify(RUNNING),
            // The installer asks this before it replaces or removes the exe.
            Event::Close => self.quit(),
            Event::PopupClosed(closed) => {
                let card = self
                    .update_card
                    .borrow_mut()
                    .take_if(|card| card.is(closed));
                if let Some(card) = card {
                    return self.after_card(card.choice());
                }
                let picture = self.report_reading(self.text_reader.card_closed(closed));
                if let Some(Picture { image, monitor }) = picture.flatten() {
                    return self.edit_recent(&image, &monitor);
                }
                let popup = self.popup.borrow_mut().take_if(|popup| popup.is(closed));
                let Some(popup) = popup else { return };
                match popup.next() {
                    Some(Next::Edit) => self.edit_recent(&popup.image, &popup.monitor),
                    Some(Next::Pin) => self.pin(popup.image.clone(), popup.center),
                    None => {}
                }
            }
            Event::WindowsChanged => {
                self.editors.borrow_mut().retain(|e| !e.is_closed());
                self.pins.borrow_mut().retain(|p| !p.is_closed());
                for request in self.shared.take_requests() {
                    match request {
                        Request::Edit(document) => self.open_editor_at_cursor(Some(document)),
                        Request::Pin(image, center) => self.pin(image, center),
                        Request::Keep(document) => self.recent.borrow_mut().add(document),
                    }
                }
            }
            _ => {}
        }
    }

    fn show_menu(&self, window: WindowRef) {
        match self.tray.menu(&self.menu_items()) {
            Ok(Some(MENU_CAPTURE)) => self.capture(window),
            Ok(Some(MENU_EDIT)) => self.edit_clipboard(window),
            Ok(Some(MENU_AUTOSTART)) => {
                if let Err(e) = autostart::set_enabled(!autostart::is_enabled()) {
                    self.tray
                        .notify(&format!("Không đổi được cài đặt. {}", e.message()));
                }
            }
            Ok(Some(MENU_PRINT_SCREEN)) => self.toggle_print_screen(window),
            Ok(Some(MENU_CHECK_UPDATES)) => {
                self.shared
                    .change_settings(|s| s.check_updates = !s.check_updates);
                self.updater.check_now();
            }
            Ok(Some(MENU_UPDATE)) => self.show_update_state(window),
            Ok(Some(MENU_VERSION)) => process::open_url(update::RELEASES_URL),
            Ok(Some(MENU_QUIT)) => self.quit(),
            Ok(Some(id)) if id >= MENU_FIRST_RECENT => {
                let document = self.recent.borrow_mut().take(id - MENU_FIRST_RECENT);
                if document.is_some() {
                    self.open_editor_at_cursor(document);
                }
            }
            _ => {}
        }
    }

    fn menu_items(&self) -> Vec<MenuItem> {
        let item = |text: &str, id, checked| MenuItem::Action {
            text: text.into(),
            id,
            checked,
        };
        let recent = self.recent.borrow().labels();
        let recent = recent
            .iter()
            .enumerate()
            .map(|(i, label)| item(label, MENU_FIRST_RECENT + i, false))
            .collect();
        let settings = self.shared.settings();
        let mut items = vec![
            item("Chụp mới\tWin+Shift+S", MENU_CAPTURE, false),
            item("Sửa ảnh từ clipboard", MENU_EDIT, false),
            MenuItem::Submenu("Ảnh gần đây", recent),
            MenuItem::Separator,
            item(
                "Khởi động cùng Windows",
                MENU_AUTOSTART,
                autostart::is_enabled(),
            ),
            item("Dùng phím PrtScn", MENU_PRINT_SCREEN, settings.print_screen),
            item(
                "Báo khi có bản mới",
                MENU_CHECK_UPDATES,
                settings.check_updates,
            ),
            MenuItem::Separator,
            item(
                &format!("Phiên bản {}", update::VERSION),
                MENU_VERSION,
                false,
            ),
            item("Thoát", MENU_QUIT, false),
        ];
        let update = match self.updater.state() {
            State::Available(new) | State::Failed(new) => {
                Some(format!("Cập nhật lên bản {}", new.version))
            }
            State::Installing(new) => Some(format!("Đang tải bản {}", new.version)),
            State::Installed(new) => Some(format!("Mở lại để dùng bản {}", new.version)),
            State::UpToDate => None,
        };
        if let Some(text) = update {
            items.splice(0..0, [item(&text, MENU_UPDATE, false), MenuItem::Separator]);
        }
        items
    }

    fn show_update_state(&self, window: WindowRef) {
        let content = match self.updater.state() {
            State::UpToDate => return,
            State::Available(new) => Content::Available(new),
            State::Installing(new) => Content::Downloading(new, self.updater.progress.clone()),
            // The user may have started editing during the download.
            State::Installed(new) if self.has_unexported_edits() => Content::RestartNeeded(new),
            State::Installed(_) => return self.restart(),
            State::Failed(_) => Content::Failed,
        };
        self.show_card(window, &content);
    }

    /// Replaces the card that is there. `arrange_card` makes it visible.
    fn show_card(&self, window: WindowRef, content: &Content) {
        let monitors = desktop::monitors();
        // Windows puts the origin on the primary monitor, where the tray is.
        let primary = monitors.iter().find(|m| m.area.contains(Point::default()));
        let Some(monitor) = primary.or(monitors.first()) else {
            return;
        };
        match UpdateCard::new(self.graphics.clone(), window, content, monitor) {
            Ok(card) => {
                self.update_card.replace(Some(card));
            }
            Err(e) => self
                .tray
                .notify(&format!("Không hiện được cập nhật. {}", e.message())),
        }
    }

    /// What belongs to a capture uses the same corner and goes first.
    fn arrange_card(&self) {
        if let Some(card) = &*self.update_card.borrow() {
            card.set_visible(self.popup.borrow().is_none() && !self.text_reader.is_busy());
        }
    }

    fn report_reading<T>(&self, result: Result<T>) -> Option<T> {
        result
            .inspect_err(|e| {
                self.tray
                    .notify(&format!("Không lấy được chữ. {}", e.message()));
            })
            .ok()
    }

    fn after_card(&self, choice: Choice) {
        match choice {
            Choice::Close => {}
            Choice::Update => {
                if let Some(release) = self.updater.available() {
                    self.updater.install(release);
                }
            }
            Choice::Restart => self.restart(),
        }
    }

    fn restart(&self) {
        self.end.set(End::Restart);
        window::quit();
    }

    fn toggle_print_screen(&self, window: WindowRef) {
        let wanted = !self.shared.settings().print_screen;
        if !wanted {
            hotkey::unregister_print_screen(window);
        } else if hotkey::register_print_screen(window).is_err() {
            self.tray.notify(PRINT_SCREEN_TAKEN);
            return;
        }
        self.shared.change_settings(|s| s.print_screen = wanted);
    }

    fn has_unexported_edits(&self) -> bool {
        self.recent.borrow().has_unexported_edits()
            || self
                .editors
                .borrow()
                .iter()
                .any(Editor::has_unexported_edits)
    }

    fn quit(&self) {
        if !self.has_unexported_edits() || process::ask_yes_no(QUIT_QUESTION) {
            window::quit();
        }
    }

    /// Opens an empty editor when the clipboard has no image.
    fn edit_clipboard(&self, window: WindowRef) {
        match clipboard::read_image(window) {
            Ok(image) => self.open_editor_at_cursor(
                image.map(|image| Document::new(Rc::new(image), process::clock_time())),
            ),
            Err(e) => self.tray.notify(&format!(
                "Không đọc được ảnh trong clipboard. {}",
                e.message()
            )),
        }
    }

    fn open_editor_at_cursor(&self, document: Option<Document>) {
        let monitors = desktop::monitors();
        let cursor = window::cursor_position().unwrap_or_default();
        let monitor = monitors.iter().find(|m| m.area.contains(cursor));
        if let Some(monitor) = monitor.or(monitors.first()) {
            self.open_editor(document, monitor);
        }
    }

    fn edit_recent(&self, image: &Rc<Image>, monitor: &Monitor) {
        let document = self.recent.borrow_mut().take_image(image);
        self.open_editor(document, monitor);
    }

    fn open_editor(&self, document: Option<Document>, monitor: &Monitor) {
        let (graphics, shared) = (self.graphics.clone(), self.shared.clone());
        match Editor::open(graphics, shared, document, monitor) {
            Ok(editor) => self.editors.borrow_mut().push(editor),
            Err(e) => self
                .tray
                .notify(&format!("Không mở được cửa sổ sửa ảnh. {}", e.message())),
        }
    }

    fn pin(&self, image: Rc<Image>, center: Point) {
        match Pin::open(self.graphics.clone(), self.shared.clone(), image, center) {
            Ok(pin) => self.pins.borrow_mut().push(pin),
            Err(e) => self
                .tray
                .notify(&format!("Không ghim được ảnh. {}", e.message())),
        }
    }

    fn capture(&self, window: WindowRef) {
        if let Err(e) = self.try_capture(window) {
            self.tray
                .notify(&format!("Có lỗi khi chụp. {}", e.message()));
        }
    }

    fn try_capture(&self, window: WindowRef) -> Result<()> {
        let previous = window::foreground();
        let popup = self.popup.take();
        let was_reading = self.text_reader.cancel();
        let card = self.update_card.borrow();
        if let Some(card) = &*card {
            card.set_visible(false);
        }
        if popup.is_some() || was_reading || card.is_some() {
            // Destroying a popup only takes effect on the next screen update.
            drop(popup);
            window::wait_for_screen_update();
        }
        drop(card);
        let snapshot = Rc::new(take_snapshot()?);
        let outcome = Overlay::open(self.graphics.clone(), snapshot.clone())?.run()?;
        match outcome {
            Outcome::Area(area) => match snapshot.image.crop(area) {
                Some(image) => self.deliver(window, image, area.center(), &snapshot),
                None => Ok(()),
            },
            Outcome::Text(area) => match snapshot.image.crop(area) {
                Some(image) => self.read_text(image, area.center(), &snapshot),
                None => Ok(()),
            },
            Outcome::Color(at) => match snapshot.image.hex_color(at) {
                Some(color) => clipboard::write_text(window, &color),
                None => Ok(()),
            },
            Outcome::Scroll(area) => self.scroll_capture(window, area, snapshot, previous),
            Outcome::Cancelled => Ok(()),
        }
    }

    fn scroll_capture(
        &self,
        window: WindowRef,
        area: Rect,
        snapshot: Rc<Snapshot>,
        previous: Option<WindowRef>,
    ) -> Result<()> {
        let Some(area) = area.intersect(&snapshot.image.bounds()) else {
            return Ok(());
        };
        if !Stitch::supports(area) {
            self.tray
                .notify("Vùng chụp cuộn quá nhỏ hoặc quá lớn. Hãy chọn lại vùng.");
            return Ok(());
        }
        let region = area.offset(snapshot.origin.x, snapshot.origin.y);
        // Start with the pixels the user selected, before restoring focus can repaint them.
        let Some(first) = snapshot.image.crop(area) else {
            return Ok(());
        };
        let monitors = snapshot.monitors.clone();
        drop(snapshot);
        let Some(monitor) = monitors
            .iter()
            .find(|m| m.area.contains(region.center()))
            .or(monitors.first())
        else {
            return Ok(());
        };
        if let Some(previous) = previous {
            previous.focus();
        }
        window::wait_for_screen_update();
        if let Some(image) =
            scroll_capture::run(self.graphics.clone(), region, first, &monitors, monitor)?
        {
            if clipboard::write_capture(window, &image).is_err() {
                self.tray
                    .notify("Đã chụp cuộn, nhưng chưa sao chép được ảnh.");
            }
            let document = Document::new(Rc::new(image), process::clock_time());
            self.open_editor(Some(document), monitor);
        }
        Ok(())
    }

    /// Copies only the text; the picture can be opened from the recent images.
    fn read_text(&self, image: Image, center: Point, snapshot: &Snapshot) -> Result<()> {
        let image = self.keep(image);
        match snapshot.monitor_at(snapshot.on_screen(center)) {
            Some(&monitor) => self.text_reader.read(Picture { image, monitor }),
            None => Ok(()),
        }
    }

    /// Adds a capture to the recent images.
    fn keep(&self, image: Image) -> Rc<Image> {
        let image = Rc::new(image);
        let document = Document::new(image.clone(), process::clock_time());
        self.recent.borrow_mut().add(document);
        image
    }

    /// Copies the capture, then shows the popup on the monitor it came from.
    fn deliver(
        &self,
        window: WindowRef,
        image: Image,
        center: Point,
        snapshot: &Snapshot,
    ) -> Result<()> {
        let copied = clipboard::write_capture(window, &image).is_ok();
        let image = self.keep(image);
        let center = snapshot.on_screen(center);
        if let Some(monitor) = snapshot.monitor_at(center) {
            let popup = Popup::show(
                self.graphics.clone(),
                window,
                image,
                copied,
                center,
                monitor,
            )?;
            self.popup.replace(Some(popup));
        }
        Ok(())
    }
}

pub fn take_snapshot() -> Result<Snapshot> {
    let screen = desktop::virtual_screen();
    let monitors = desktop::monitors();
    Ok(Snapshot {
        image: capture::capture(screen)?,
        origin: Point {
            x: screen.left,
            y: screen.top,
        },
        windows: desktop::visible_windows(&monitors),
        monitors,
        cursor: window::cursor_position()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows a popup; clicking it must open an editor, and pressing its pin button
    /// a pin. A second editor and an empty one follow. The test ends when all
    /// windows are closed, and everything edited must be in the recent list:
    /// `cargo test -- --ignored popup_leads_to_editors`
    #[test]
    #[ignore]
    fn popup_leads_to_editors() {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(25);
        process::init().unwrap();
        let image = |width| {
            Rc::new(Image {
                width,
                height: 200,
                pixels: vec![230; width as usize * 200 * 4],
            })
        };
        let app: Rc<RefCell<Option<App>>> = Rc::default();
        let handler_app = app.clone();
        let window = Window::new(Kind::Hidden, Rect::default(), move |window, event| {
            if let Some(app) = &*handler_app.borrow() {
                app.on(window, event);
            }
        })
        .unwrap();
        let graphics = Rc::new(Graphics::new().unwrap());
        let monitor = desktop::monitors()[0];
        let owner = window.handle();
        let captured = image(300);
        let center = Point { x: 600, y: 400 };
        let popup = Popup::show(
            graphics.clone(),
            owner,
            captured.clone(),
            true,
            center,
            &monitor,
        );
        let shared = Rc::new(Shared::new(owner, settings::Settings::default()));
        let new = App::new(
            graphics,
            owner,
            Tray::new(owner).unwrap(),
            shared,
            Updater::new(owner.waker()),
        );
        new.popup.replace(Some(popup.unwrap()));
        new.recent
            .borrow_mut()
            .add(Document::new(captured, "09:05".into()));
        *app.borrow_mut() = Some(new);
        let start = std::time::Instant::now();
        owner.start_timer(LIMIT.as_millis() as u32);
        let wait_for = |count: usize| {
            window::pump_until(|| {
                let app = app.borrow();
                let editors = app.as_ref().map_or(0, |app| app.editors.borrow().len());
                editors == count || start.elapsed() >= LIMIT
            });
            assert!(start.elapsed() < LIMIT, "waited for {count} editors");
        };
        wait_for(1);
        if let Some(app) = &*app.borrow() {
            assert!(app.popup.borrow().is_none());
            assert!(app.recent.borrow().labels().is_empty());
            let document = Document::new(image(500), "09:06".into());
            app.shared.request(Request::Edit(document));
        }
        wait_for(2);
        if let Some(app) = &*app.borrow() {
            app.open_editor_at_cursor(None);
        }
        wait_for(0);
        window::pump_until(|| {
            let app = app.borrow();
            let pins = app.as_ref().map_or(0, |app| app.pins.borrow().len());
            pins == 0 || start.elapsed() >= LIMIT
        });
        if let Some(app) = &*app.borrow() {
            assert!(app.pins.borrow().is_empty());
            assert_eq!(app.recent.borrow().labels().len(), 2);
        }
        app.borrow_mut().take();
    }
}
