//! Connects hotkeys and the tray to the capture flow.

use std::cell::RefCell;
use std::rc::Rc;

use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::d2d::Graphics;
use crate::platform::tray::Tray;
use crate::platform::window::{self, Event, Kind, Window, WindowRef};
use crate::platform::{Result, capture, clipboard, desktop, hotkey};
use crate::selection::Outcome;
use crate::ui::overlay::{self, Overlay, Snapshot};
use crate::ui::popup::Popup;

const MENU: [&str; 2] = ["Chụp mới\tWin+Shift+S", "Thoát"];
const MENU_CAPTURE: usize = 0;
const MENU_QUIT: usize = 1;
const RUNNING: &str = "Đang chạy nền. Bấm Win+Shift+S để chụp.";

struct App {
    graphics: Rc<Graphics>,
    tray: Tray,
    popup: RefCell<Option<Popup>>,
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
                Ok(Some(MENU_QUIT)) => window::quit(),
                _ => {}
            },
            Event::TaskbarCreated => self.tray.add(),
            Event::LaunchedAgain => self.tray.notify(RUNNING),
            Event::PopupClosed(closed) => {
                self.popup.borrow_mut().take_if(|popup| popup.is(closed));
            }
            _ => {}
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
