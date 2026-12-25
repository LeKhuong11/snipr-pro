//! Connects hotkeys and the tray to the capture flow.

use std::cell::RefCell;
use std::rc::Rc;

use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::d2d::Graphics;
use crate::platform::desktop::Monitor;
use crate::platform::tray::Tray;
use crate::platform::window::{self, Event, Kind, Window, WindowRef};
use crate::platform::{Result, capture, clipboard, desktop, hotkey};
use crate::selection::Outcome;
use crate::ui::editor::{self, Editor};
use crate::ui::overlay::{self, Overlay, Snapshot};
use crate::ui::popup::Popup;

const MENU: [&str; 3] = ["Chụp mới\tWin+Shift+S", "Sửa ảnh từ clipboard", "Thoát"];
const MENU_CAPTURE: usize = 0;
const MENU_EDIT: usize = 1;
const MENU_QUIT: usize = 2;
const RUNNING: &str = "Đang chạy nền. Bấm Win+Shift+S để chụp.";

struct App {
    graphics: Rc<Graphics>,
    tray: Tray,
    popup: RefCell<Option<Popup>>,
    editors: RefCell<Vec<Editor>>,
    shared: Rc<editor::Shared>,
}

/// Runs until the user quits from the tray.
pub fn run() -> Result<()> {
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
    // The app has no window, so without a message it looks like nothing started.
    match hotkey::register_print_screen(window.handle()) {
        Ok(()) => tray.notify(RUNNING),
        Err(_) => tray.notify(&format!("{RUNNING} Phím PrtScn đang bị app khác dùng.")),
    }
    *app.borrow_mut() = Some(App {
        graphics,
        tray,
        popup: RefCell::default(),
        editors: RefCell::default(),
        shared: Rc::new(editor::Shared::new(window.handle())),
    });
    window::pump_until(|| false);
    // Removes the tray icon while the window still exists.
    app.borrow_mut().take();
    Ok(())
}

impl App {
    /// Runs inside the window's handler, which stays borrowed for the whole
    /// capture. A second hotkey press meanwhile is therefore ignored.
    fn on(&self, window: WindowRef, event: Event) {
        match event {
            Event::CaptureHotkey | Event::TrayClick => self.capture(window),
            Event::TrayMenu => match self.tray.menu(&MENU) {
                Ok(Some(MENU_CAPTURE)) => self.capture(window),
                Ok(Some(MENU_EDIT)) => self.edit_clipboard(window),
                Ok(Some(MENU_QUIT)) => window::quit(),
                _ => {}
            },
            Event::TaskbarCreated => self.tray.add(),
            Event::LaunchedAgain => self.tray.notify(RUNNING),
            Event::PopupClosed(closed) => {
                let popup = self.popup.borrow_mut().take_if(|popup| popup.is(closed));
                if let Some((image, monitor)) = popup.and_then(|popup| popup.edit_request()) {
                    self.open_editor(Some(image), &monitor);
                }
            }
            Event::EditorsChanged => {
                self.editors.borrow_mut().retain(|e| !e.is_closed());
                for image in self.shared.take_pending() {
                    self.open_editor_at_cursor(Some(image));
                }
            }
            _ => {}
        }
    }

    /// Opens an empty editor when the clipboard has no image.
    fn edit_clipboard(&self, window: WindowRef) {
        match clipboard::read_image(window) {
            Ok(image) => self.open_editor_at_cursor(image),
            Err(e) => self.tray.notify(&format!(
                "Không đọc được ảnh trong clipboard. {}",
                e.message()
            )),
        }
    }

    fn open_editor_at_cursor(&self, image: Option<Image>) {
        let monitors = desktop::monitors();
        let cursor = window::cursor_position().unwrap_or_default();
        let monitor = monitors.iter().find(|m| m.area.contains(cursor));
        if let Some(monitor) = monitor.or(monitors.first()) {
            self.open_editor(image.map(Rc::new), monitor);
        }
    }

    fn open_editor(&self, image: Option<Rc<Image>>, monitor: &Monitor) {
        let (graphics, shared) = (self.graphics.clone(), self.shared.clone());
        match Editor::open(graphics, shared, image, monitor) {
            Ok(editor) => self.editors.borrow_mut().push(editor),
            Err(e) => self
                .tray
                .notify(&format!("Không mở được cửa sổ sửa ảnh. {}", e.message())),
        }
    }

    fn capture(&self, window: WindowRef) {
        if let Err(e) = self.try_capture(window) {
            self.tray
                .notify(&format!("Có lỗi khi chụp. {}", e.message()));
        }
    }

    fn try_capture(&self, window: WindowRef) -> Result<()> {
        if self.popup.take().is_some() {
            window::wait_for_screen_update();
        }
        let snapshot = Rc::new(take_snapshot()?);
        let outcome = Overlay::open(self.graphics.clone(), snapshot.clone())?.run()?;
        match outcome {
            Outcome::Area(area) => match snapshot.image.crop(area) {
                Some(image) => self.deliver(window, image, area.center(), &snapshot),
                None => Ok(()),
            },
            Outcome::Color(at) => match snapshot.image.hex_color(at) {
                Some(color) => clipboard::write_text(window, &color),
                None => Ok(()),
            },
            Outcome::Cancelled => Ok(()),
        }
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
        let center = Point {
            x: center.x + snapshot.origin.x,
            y: center.y + snapshot.origin.y,
        };
        let monitors = &snapshot.monitors;
        let monitor = monitors
            .iter()
            .find(|m| m.area.contains(center))
            .or(monitors.first());
        if let Some(monitor) = monitor {
            let popup = Popup::show(self.graphics.clone(), window, image, copied, monitor)?;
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
    use crate::platform::process;

    /// Shows a popup; clicking it must open an editor. A second editor and an
    /// empty one follow, and the test ends when all of them are closed:
    /// `cargo test -- --ignored popup_leads_to_editors`
    #[test]
    #[ignore]
    fn popup_leads_to_editors() {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(25);
        process::init().unwrap();
        let image = |width| Image {
            width,
            height: 200,
            pixels: vec![230; width as usize * 200 * 4],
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
        let popup = Popup::show(graphics.clone(), owner, image(300), true, &monitor).unwrap();
        *app.borrow_mut() = Some(App {
            graphics,
            tray: Tray::new(owner).unwrap(),
            popup: RefCell::new(Some(popup)),
            editors: RefCell::default(),
            shared: Rc::new(editor::Shared::new(owner)),
        });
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
            app.shared.request_editor(image(500));
        }
        wait_for(2);
        if let Some(app) = &*app.borrow() {
            app.open_editor_at_cursor(None);
        }
        wait_for(0);
        app.borrow_mut().take();
    }
}
