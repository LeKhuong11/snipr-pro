//! Work on another thread whose result comes back to the app.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use crate::platform::window::Waker;

/// Says whether anybody still waits for the result.
pub type IsWanted<'a> = dyn Fn() -> bool + Sync + 'a;

/// Dropping it drops the result too, and tells the work that nobody wants it.
pub struct Task<T> {
    receiver: Receiver<T>,
    _wanted: Arc<()>,
}

impl<T: Send + 'static> Task<T> {
    pub fn start(waker: Waker, work: impl FnOnce(&IsWanted<'_>) -> T + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        let wanted = Arc::new(());
        let is_wanted = Arc::downgrade(&wanted);
        thread::spawn(move || {
            if sender.send(work(&|| is_wanted.strong_count() > 0)).is_ok() {
                waker.wake();
            }
        });
        Self {
            receiver,
            _wanted: wanted,
        }
    }

    /// The result, once.
    pub fn take(&self) -> Option<T> {
        self.receiver.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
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
        let task = Task::start(window.handle().waker(), move |_| wait.recv().unwrap());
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
    fn a_dropped_task_is_told_and_does_not_deliver() {
        let window = window();
        let (go, wait) = mpsc::channel::<()>();
        let (tell, told) = mpsc::channel();
        let result = Arc::new(());
        let copy = result.clone();
        let task = Task::start(window.handle().waker(), move |is_wanted| {
            tell.send(is_wanted()).unwrap();
            wait.recv().unwrap();
            tell.send(is_wanted()).unwrap();
            copy
        });
        assert_eq!(told.recv_timeout(LIMIT), Ok(true));
        drop(task);
        go.send(()).unwrap();
        assert_eq!(told.recv_timeout(LIMIT), Ok(false));
        // Nobody keeps the result.
        wait_until(|| Arc::strong_count(&result) == 1);
    }
}
