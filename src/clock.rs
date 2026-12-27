//! Where the time of a frame goes, for whoever works on the app: with
//! GREYBOX_CLOCK set, the time spent in each place is printed on leaving.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

thread_local!(static TIMES: RefCell<Vec<(&'static str, u32, f64, f64)>> = const { RefCell::new(Vec::new()) });

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GREYBOX_CLOCK").is_some())
}

/// Counts from where it is made to where it is dropped.
pub struct Span(Option<(&'static str, Instant)>);

pub fn span(name: &'static str) -> Span {
    Span(on().then(|| (name, Instant::now())))
}

impl Drop for Span {
    fn drop(&mut self) {
        let Some((name, from)) = self.0.take() else { return };
        let ms = from.elapsed().as_secs_f64() * 1000.0;
        TIMES.with_borrow_mut(|t| match t.iter_mut().find(|e| e.0 == name) {
            Some(e) => *e = (name, e.1 + 1, e.2 + ms, e.3.max(ms)),
            None => t.push((name, 1, ms, ms)),
        });
    }
}

/// Forgets what was counted (what it took to open a file, for instance).
pub fn reset() {
    TIMES.with_borrow_mut(|t| t.clear());
}

pub fn print() {
    TIMES.with_borrow(|t| {
        for (name, n, sum, most) in t {
            println!("clock {name:<12} {n:>5} times · {:>8.3} ms each · {most:>8.3} at most", sum / *n as f64);
        }
    });
}
