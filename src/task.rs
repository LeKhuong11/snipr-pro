//! Work on another thread whose result comes back to the app.

use std::sync::mpsc::{self, Receiver};
use std::thread;

use crate::platform::window::Waker;

/// Dropping it drops the result too; the work itself runs to its end.
pub struct Task<T>(Receiver<T>);

impl<T: Send + 'static> Task<T> {
    pub fn start(waker: Waker, work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            if sender.send(work()).is_ok() {
                waker.wake();
            }
        });
        Self(receiver)
    }

    /// The result, once.
    pub fn take(&self) -> Option<T> {
        self.0.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::geometry::Rect;
    use crate::platform::window::{Kind, Window};

    const LIMIT: Duration = Duration::from_secs(5);

    fn wait_until(is_done: impl Fn() -> bool) {
        let start = Instant::now();
        while !is_done() {
            assert!(start.elapsed() < LIMIT, "waited too long");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn window() -> Window {
        Window::new(Kind::Hidden, Rect::default(), |_, _| {}).unwrap()
    }

    #[test]
    fn a_result_is_taken_once() {
        let window = window();
        let (go, wait) = mpsc::channel();
        let task = Task::start(window.handle().waker(), move || wait.recv().unwrap());
        assert_eq!(task.take(), None);
        go.send(7).unwrap();
        let result = std::cell::Cell::new(None);
        wait_until(|| {
            result.set(task.take());
            result.get().is_some()
        });
        assert_eq!(result.get(), Some(7));
        assert_eq!(task.take(), None);
    }

    #[test]
    fn a_dropped_task_does_not_deliver() {
        let window = window();
        let (go, wait) = mpsc::channel::<()>();
        let result = Arc::new(());
        let copy = result.clone();
        let task = Task::start(window.handle().waker(), move || {
            wait.recv().unwrap();
            copy
        });
        drop(task);
        go.send(()).unwrap();
        // Nobody keeps the result.
        wait_until(|| Arc::strong_count(&result) == 1);
    }
}
