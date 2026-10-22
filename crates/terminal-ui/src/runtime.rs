//! Desktop supplies the concrete PTY adapter. Cleanup must observe actual runtime completion.
use alacritty_terminal::{Term, event::EventListener, vte::ansi::Rgb};
use std::{path::Path, sync::Arc, time::Instant};
mod absent;
pub use absent::{NoTerminalEvents, NoTerminalRuntime};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalSize {
    pub rows: u16,
    pub columns: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            rows: 24,
            columns: 80,
            cell_width: 8,
            cell_height: 18,
        }
    }
}

impl alacritty_terminal::grid::Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.rows as usize
    }
    fn screen_lines(&self) -> usize {
        self.rows as usize
    }
    fn columns(&self) -> usize {
        self.columns as usize
    }
}

pub trait TerminalFactory: Send + 'static {
    type Runtime: TerminalRuntime;
    fn spawn(self, root: &Path) -> Result<Arc<Self::Runtime>, String>;
}
pub trait TerminalRuntime: Send + Sync + 'static {
    type Events: EventListener;
    fn with_term<T>(&self, read: impl FnOnce(&mut Term<Self::Events>) -> T) -> T;
    fn take_changed(&self) -> bool;
    fn title(&self) -> String;
    fn set_default_colors(&self, foreground: Rgb, background: Rgb);
    fn default_color(index: usize, defaults: [Rgb; 2]) -> Rgb;
    fn error(&self) -> Option<String>;
    fn exited(&self) -> bool;
    fn cleanup_finished(&self) -> bool;
    fn write(&self, bytes: Vec<u8>) -> Result<(), String>;
    fn resize(&self, size: TerminalSize) -> Result<(), String>;
    fn request_shutdown(&self);
    fn shutdown_until(&self, deadline: Instant) -> Result<(), String>;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use alacritty_terminal::{event::Event, term::Config};
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    pub(crate) struct Events;
    impl EventListener for Events {
        fn send_event(&self, _: Event) {}
    }
    pub(crate) struct Fixture {
        term: Mutex<Term<Events>>,
        closing: AtomicBool,
        reaped: AtomicBool,
        requests: AtomicUsize,
        changed: AtomicBool,
        shutdown_deadlines: Mutex<Vec<Instant>>,
        shutdown_failure: Mutex<Option<String>>,
    }
    impl Fixture {
        pub(crate) fn new() -> Self {
            Self {
                term: Mutex::new(Term::new(
                    Config::default(),
                    &TerminalSize::default(),
                    Events,
                )),
                closing: AtomicBool::new(false),
                reaped: AtomicBool::new(false),
                requests: AtomicUsize::new(0),
                changed: AtomicBool::new(false),
                shutdown_deadlines: Mutex::new(Vec::new()),
                shutdown_failure: Mutex::new(None),
            }
        }
        pub(crate) fn reap(&self) {
            self.reaped.store(true, Ordering::SeqCst);
        }
        pub(crate) fn closing(&self) -> bool {
            self.closing.load(Ordering::SeqCst)
        }
        pub(crate) fn requests(&self) -> usize {
            self.requests.load(Ordering::SeqCst)
        }
        pub(crate) fn mark_changed(&self) {
            self.changed.store(true, Ordering::SeqCst);
        }
        pub(crate) fn shutdown_deadlines(&self) -> Vec<Instant> {
            self.shutdown_deadlines.lock().unwrap().clone()
        }
        pub(crate) fn fail_shutdown(&self, failure: &str) {
            *self.shutdown_failure.lock().unwrap() = Some(failure.into());
        }
    }
    impl TerminalRuntime for Fixture {
        type Events = Events;
        fn with_term<T>(&self, read: impl FnOnce(&mut Term<Events>) -> T) -> T {
            read(&mut self.term.lock().unwrap())
        }
        fn take_changed(&self) -> bool {
            self.changed.swap(false, Ordering::SeqCst)
        }
        fn title(&self) -> String {
            String::new()
        }
        fn set_default_colors(&self, _: Rgb, _: Rgb) {}
        fn default_color(_: usize, defaults: [Rgb; 2]) -> Rgb {
            defaults[0]
        }
        fn error(&self) -> Option<String> {
            None
        }
        fn exited(&self) -> bool {
            self.reaped.load(Ordering::SeqCst)
        }
        fn cleanup_finished(&self) -> bool {
            self.reaped.load(Ordering::SeqCst)
        }
        fn write(&self, _: Vec<u8>) -> Result<(), String> {
            Ok(())
        }
        fn resize(&self, _: TerminalSize) -> Result<(), String> {
            Ok(())
        }
        fn request_shutdown(&self) {
            self.requests.fetch_add(1, Ordering::SeqCst);
            self.closing.store(true, Ordering::SeqCst);
        }
        fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
            self.shutdown_deadlines.lock().unwrap().push(deadline);
            self.request_shutdown();
            if let Some(failure) = self.shutdown_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            if self.cleanup_finished() {
                Ok(())
            } else {
                Err("not reaped".into())
            }
        }
    }
    #[test]
    fn shutdown_request_is_not_cleanup_observation() {
        let runtime = Fixture::new();
        runtime.request_shutdown();
        runtime.with_term(|term| {
            use alacritty_terminal::{
                index::{Column, Line, Point, Side},
                selection::{Selection, SelectionType},
            };
            term.selection = Some(Selection::new(
                SelectionType::Simple,
                Point::new(Line(0), Column(0)),
                Side::Left,
            ));
            assert!(term.selection.is_some());
        });
        assert!(runtime.with_term(|term| term.selection.is_some()));
        assert!(!runtime.cleanup_finished());
        assert!(runtime.shutdown_until(Instant::now()).is_err());
        runtime.reaped.store(true, Ordering::SeqCst);
        assert!(runtime.cleanup_finished());
        assert!(runtime.shutdown_until(Instant::now()).is_ok());
    }
}
