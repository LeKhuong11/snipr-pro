//! Keeps a small control bar open while the user scrolls the selected region.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::{scaled, theme};
use crate::config::behavior::{
    SCROLL_GAP_GRACE, SCROLL_SAMPLE_MS, WARNING_FLASHES, WARNING_HALF_PERIOD_MS,
};
use crate::config::colors::{OVERLAY_ACCENT, OVERLAY_DIM, WHITE};
use crate::config::layout::scroll_card::*;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics};
use crate::platform::desktop::{self, Monitor};
use crate::platform::scroll_input::ScrollWheel;
use crate::platform::window::{self, Event, Kind, Window, WindowRef};
use crate::platform::{Result, capture};
use crate::stitch::{Added, Stitch};

fn warning_border(elapsed: Duration) -> Option<bool> {
    let phase = elapsed.as_millis() / WARNING_HALF_PERIOD_MS;
    (phase < WARNING_FLASHES * 2).then_some(phase.is_multiple_of(2))
}

type Completion = Result<Option<Image>>;

#[derive(Default)]
struct ScrollActivity {
    started: bool,
}

impl ScrollActivity {
    fn observe(&mut self, status: Added, wheel: bool, checking_final_gap: bool) -> Added {
        self.started |= wheel || status == Added::Extended;
        if status == Added::Gap && !self.started && !checking_final_gap {
            Added::Unchanged
        } else {
            status
        }
    }
}

pub fn run(
    graphics: Rc<Graphics>,
    region: Rect,
    first: Image,
    monitors: &[Monitor],
    monitor: &Monitor,
) -> Completion {
    let result = Rc::new(Cell::new(None));
    let done = Rc::new(Cell::new(false));
    let guide = show_guide(
        graphics.clone(),
        region,
        monitor.scale,
        result.clone(),
        done.clone(),
    )?;
    // The guide paints synchronously and can end the session before controls open.
    if done.get() {
        return result.take().unwrap_or(Ok(None));
    }
    let placement = Placement::choose(region, monitors, monitor);
    let in_the_way = Rc::new(Cell::new(region.intersect(&placement.area).is_some()));
    let mut state = State {
        graphics,
        region,
        placement,
        stitch: Some(Stitch::new(first)),
        status: Added::Unchanged,
        result: result.clone(),
        done: done.clone(),
        canvas: None,
        pressed: None,
        finish_partial: false,
        warning_flash: None,
        gap_since: None,
        activity: ScrollActivity::default(),
        in_the_way: in_the_way.clone(),
    };
    let control = Window::new(Kind::Popup, placement.area, move |window, event| {
        state.on(window, event);
    })?;
    let window = control.handle();
    if in_the_way.get() && window.exclude_from_capture().is_ok() {
        in_the_way.set(false);
    }
    let _wheel = ScrollWheel::watch(region.expand(scaled(WHEEL_REACH, monitor.scale))).ok();
    // Keep wheel input with the app being captured.
    window.show_without_focus();
    window.start_timer(SCROLL_SAMPLE_MS);
    window::pump_until(|| done.get());
    drop(control);
    drop(guide);
    result.take().unwrap_or(Ok(None))
}

fn show_guide(
    graphics: Rc<Graphics>,
    region: Rect,
    scale: f32,
    result: Rc<Cell<Option<Completion>>>,
    done: Rc<Cell<bool>>,
) -> Result<Window> {
    let desktop = desktop::virtual_screen();
    let bounds = Rect::new(0, 0, desktop.width(), desktop.height());
    // Window regions use local coordinates, even on a desktop with a negative origin.
    let hole = region.offset(-desktop.left, -desktop.top);
    let mut canvas = None;
    let guide = Window::new(Kind::ScrollGuide, desktop, move |window, event| {
        if event != Event::Paint || done.get() {
            return;
        }
        let painted = (|| {
            let target = match &canvas {
                Some(target) => target,
                None => canvas.insert(graphics.canvas(window, bounds.width(), bounds.height())?),
            };
            target.begin();
            // Both the dimming and the border stay outside the pixels being stitched.
            let drawn = target
                .fill(bounds, Color::new(OVERLAY_DIM.rgb, 1.0))
                .and_then(|()| target.outline(hole, OUTLINE_WIDTH * scale, OVERLAY_ACCENT));
            let frame = target.end();
            drawn.and(frame)
        })();
        match painted {
            Ok(Frame::Shown) => {}
            Ok(Frame::DeviceLost) => {
                canvas = None;
                window.redraw();
            }
            Err(error) => {
                result.set(Some(Err(error)));
                done.set(true);
            }
        }
    })?;
    let window = guide.handle();
    window.set_cutout(bounds, hole)?;
    window.set_opacity(OVERLAY_DIM.alpha);
    window.show_without_focus();
    window.paint_now();
    Ok(guide)
}

#[derive(Clone, Copy)]
struct Placement {
    area: Rect,
    scale: f32,
}

impl Placement {
    fn choose(region: Rect, monitors: &[Monitor], preferred: &Monitor) -> Self {
        for monitor in
            std::iter::once(preferred).chain(monitors.iter().filter(|m| m.area != preferred.area))
        {
            let fallback = Self::at_top(monitor, region.center().x);
            let room = monitor.work_area;
            let area = fallback.area;
            let gap = scaled(DISTANCE, monitor.scale);
            let candidates = [
                area,
                area.offset(0, region.bottom + gap - area.top),
                area.offset(0, region.top - gap - area.bottom),
                area.offset(region.right + gap - area.left, 0),
                area.offset(region.left - gap - area.right, 0),
            ];
            if let Some(area) = candidates.into_iter().find(|area| {
                room.intersect(area) == Some(*area) && region.intersect(area).is_none()
            }) {
                return Self { area, ..fallback };
            }
        }
        // Full-screen selections can leave no room outside the capture region.
        Self::at_top(preferred, region.center().x)
    }

    fn at_top(monitor: &Monitor, center: i32) -> Self {
        let scale = monitor.scale;
        let room = monitor.work_area;
        let width = scaled(WIDTH, scale).min(room.width());
        let height = scaled(HEIGHT, scale);
        let left = (center - width / 2).clamp(room.left, room.right - width);
        let top = room.top + scaled(DISTANCE, scale);
        Self {
            area: Rect::new(left, top, left + width, top + height),
            scale,
        }
    }

    fn buttons(self) -> [(Action, Rect); 2] {
        let px = |n| scaled(n, self.scale);
        let bottom = self.area.height() - px(BUTTONS_BOTTOM);
        let right = self.area.width() - px(BUTTONS_RIGHT);
        let left = right - px(FINISH_WIDTH);
        [
            (
                Action::Finish,
                Rect::new(left, bottom - px(BUTTON_HEIGHT), right, bottom),
            ),
            (
                Action::Cancel,
                Rect::new(
                    left - px(BUTTON_GAP) - px(CANCEL_WIDTH),
                    bottom - px(BUTTON_HEIGHT),
                    left - px(BUTTON_GAP),
                    bottom,
                ),
            ),
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Finish,
    Cancel,
}

struct State {
    graphics: Rc<Graphics>,
    region: Rect,
    placement: Placement,
    stitch: Option<Stitch>,
    status: Added,
    result: Rc<Cell<Option<Completion>>>,
    done: Rc<Cell<bool>>,
    canvas: Option<Canvas>,
    pressed: Option<Action>,
    finish_partial: bool,
    warning_flash: Option<(Instant, bool)>,
    gap_since: Option<Instant>,
    activity: ScrollActivity,
    /// The controls would show up in the capture and must be hidden for each one.
    in_the_way: Rc<Cell<bool>>,
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        let result = match event {
            Event::Paint => self.paint(window),
            Event::Timer => self
                .sample(window, false)
                .map(|()| self.update_warning(window)),
            Event::LeftDown(at) => {
                self.pressed = self.hit(at);
                return;
            }
            Event::LeftUp(at) => {
                let pressed = self.pressed.take();
                match pressed.filter(|action| Some(*action) == self.hit(at)) {
                    Some(Action::Cancel) => self.finish(window, Ok(None)),
                    // Take one last sample in case scrolling ended between timer ticks.
                    Some(Action::Finish) => match self.sample(window, true) {
                        Err(error) => self.finish(window, Err(error)),
                        Ok(()) if self.status == Added::Gap && !self.finish_partial => {
                            // Require confirmation before returning an incomplete image.
                            self.finish_partial = true;
                            window.redraw();
                        }
                        Ok(()) => {
                            let image = self.stitch.take().map(Stitch::finish);
                            self.finish(window, Ok(image));
                        }
                    },
                    None => {}
                }
                return;
            }
            Event::Close => {
                self.finish(window, Ok(None));
                return;
            }
            _ => return,
        };
        if let Err(error) = result {
            self.finish(window, Err(error));
        }
    }

    fn hit(&self, at: Point) -> Option<Action> {
        self.placement
            .buttons()
            .into_iter()
            .find_map(|(action, rect)| rect.contains(at).then_some(action))
    }

    fn sample(&mut self, window: WindowRef, finishing: bool) -> Result<()> {
        if self.status == Added::Limit {
            return Ok(());
        }
        if self.in_the_way.get() {
            // Keep the buttons visible and clickable while the pointer is over them.
            if !finishing
                && window::cursor_position().is_ok_and(|at| self.placement.area.contains(at))
            {
                return Ok(());
            }
            // The controls must be out of the composed desktop before BitBlt.
            window.hide();
            window::wait_for_screen_update();
        }
        let frame = capture::capture(self.region);
        if self.in_the_way.get() {
            window.show_without_focus();
        }
        let frame = frame?;
        if let Some(stitch) = &mut self.stitch {
            let wheel = ScrollWheel::take();
            // Timer samples must keep the gap visible while Finish awaits confirmation.
            let checking_final_gap = finishing || self.finish_partial;
            // A local repaint can hide a real jump once the user starts scrolling.
            let status = if checking_final_gap || wheel || self.activity.started {
                stitch.add(&frame)
            } else {
                stitch.add_during_hover(&frame)
            };
            let status = self.activity.observe(status, wheel, checking_final_gap);
            if status == Added::Gap {
                // A frame taken during a scrolling animation may not match yet.
                let since = self.gap_since.get_or_insert_with(Instant::now);
                if !finishing && since.elapsed() < SCROLL_GAP_GRACE {
                    return Ok(());
                }
            } else {
                self.gap_since = None;
            }
            match status {
                Added::Unchanged if self.status != Added::Gap => return Ok(()),
                Added::Limit => window.stop_timer(),
                _ => {}
            }
            if status == Added::Extended || self.status != status {
                self.status = status;
                self.finish_partial = false;
                // Flash once per gap, even if subsequent samples still cannot be stitched.
                self.warning_flash = (status == Added::Gap).then(|| (Instant::now(), true));
                window.redraw();
            }
        }
        Ok(())
    }

    fn update_warning(&mut self, window: WindowRef) {
        let Some((start, was_visible)) = self.warning_flash else {
            return;
        };
        let phase = warning_border(start.elapsed());
        self.warning_flash = phase.map(|visible| (start, visible));
        if phase.unwrap_or(false) != was_visible {
            window.redraw();
        }
    }

    fn finish(&self, window: WindowRef, result: Completion) {
        window.stop_timer();
        window.hide();
        self.result.set(Some(result));
        self.done.set(true);
    }

    fn paint(&mut self, window: WindowRef) -> Result<()> {
        let (width, height) = window.inner_size();
        if self.canvas.is_none() {
            self.canvas = Some(self.graphics.transparent_canvas(window, width, height)?);
        }
        if let Some(canvas) = &self.canvas {
            canvas.begin();
            canvas.clear();
            let drawn = self.draw(canvas, Rect::new(0, 0, width, height));
            let frame = canvas.end();
            drawn?;
            if let Frame::DeviceLost = frame? {
                self.canvas = None;
                window.redraw();
            }
        }
        Ok(())
    }

    fn draw(&self, canvas: &Canvas, bounds: Rect) -> Result<()> {
        let theme = theme::current();
        let scale = self.placement.scale;
        let px = |n| scaled(n, scale);
        canvas.fill_rounded(bounds, RADIUS * scale, theme.surface)?;
        let (edge, stroke) = if self.warning_flash.is_some_and(|(_, visible)| visible) {
            (theme.warning, WARNING_STROKE * scale)
        } else {
            (theme.border, 1.0)
        };
        canvas.stroke_rounded(
            bounds.expand(-px(EDGE_INSET)),
            EDGE_RADIUS * scale,
            stroke,
            edge,
        )?;
        let hint = match self.status {
            Added::Gap if self.finish_partial => "Bấm Hoàn tất lần nữa để lấy phần đã ghép",
            Added::Gap => "Cuộn lại một chút rồi tiếp tục chậm hơn",
            Added::Limit => "Đã đạt giới hạn chiều dài ảnh",
            _ => "Cuộn xuống trong vùng đã chọn",
        };
        let hint = canvas.text(hint, FONT_SIZE * scale)?;
        let hint_color = match self.status {
            Added::Gap | Added::Limit => theme.warning,
            _ => theme.text,
        };
        canvas.draw_text(
            &hint,
            Point {
                x: px(TEXT_LEFT),
                y: px(HINT_TOP),
            },
            hint_color,
        )?;
        if let Some(stitch) = &self.stitch {
            let height = canvas.text(&format!("{} px", stitch.height()), LENGTH_FONT * scale)?;
            canvas.draw_text(
                &height,
                Point {
                    x: px(TEXT_LEFT),
                    y: px(LENGTH_TOP),
                },
                theme.muted,
            )?;
        }
        for (action, area) in self.placement.buttons() {
            let (label, fill, color) = match action {
                Action::Finish => ("Hoàn tất", theme.accent, WHITE),
                Action::Cancel => ("Hủy", theme.hover, theme.text),
            };
            canvas.fill_rounded(area, BUTTON_RADIUS * scale, fill)?;
            let text = canvas.text(label, FONT_SIZE * scale)?;
            let center = area.center();
            canvas.draw_text(
                &text,
                Point {
                    x: center.x - text.width / 2,
                    y: center.y - text.height / 2,
                },
                color,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_only_changes_do_not_warn_before_a_scroll() {
        let mut activity = ScrollActivity::default();
        for _ in 0..5 {
            assert_eq!(activity.observe(Added::Gap, false, false), Added::Unchanged);
        }
        assert_eq!(activity.observe(Added::Gap, true, false), Added::Gap);
    }

    #[test]
    fn confirmed_scroll_without_a_wheel_event_also_enables_warnings() {
        let mut activity = ScrollActivity::default();
        assert_eq!(
            activity.observe(Added::Extended, false, false),
            Added::Extended
        );
        assert_eq!(activity.observe(Added::Gap, false, false), Added::Gap);
    }

    #[test]
    fn finishing_checks_for_a_gap_even_without_a_wheel_event() {
        let mut activity = ScrollActivity::default();
        assert_eq!(activity.observe(Added::Gap, false, false), Added::Unchanged);
        assert_eq!(activity.observe(Added::Gap, false, true), Added::Gap);
    }

    #[test]
    fn gap_warning_flashes_three_times_then_stops() {
        let phase = |n| warning_border(Duration::from_millis(n * WARNING_HALF_PERIOD_MS as u64));
        assert_eq!(
            (0..7).map(phase).collect::<Vec<_>>(),
            [
                Some(true),
                Some(false),
                Some(true),
                Some(false),
                Some(true),
                Some(false),
                None,
            ]
        );
    }

    fn monitor(area: Rect) -> Monitor {
        Monitor {
            area,
            work_area: area,
            scale: 1.0,
        }
    }

    #[test]
    fn controls_prefer_the_capture_monitor_but_stay_out_of_the_image() {
        let left = monitor(Rect::new(-1920, 0, 0, 1080));
        let right = monitor(Rect::new(0, 0, 1920, 1080));
        let region = Rect::new(-800, 0, -50, 600);
        let placement = Placement::choose(region, &[left, right], &left);
        assert_eq!(left.area.intersect(&placement.area), Some(placement.area));
        assert_eq!(region.intersect(&placement.area), None);

        let placement = Placement::choose(left.area, &[left, right], &left);
        assert_eq!(right.area.intersect(&placement.area), Some(placement.area));
    }
}
