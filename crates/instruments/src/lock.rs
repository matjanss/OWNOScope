//! Locking that does not carry one thread's panic into the others.
//!
//! `Mutex::lock().unwrap()` panics in every thread that comes after one that panicked
//! while holding the lock, so a fault in the capture thread would take the window down
//! with it. What these locks guard (settings, queues, logs) stays usable after a panic,
//! so [`Locked::locked`] takes the guard anyway.

use std::sync::{Mutex, MutexGuard};

pub trait Locked<T: ?Sized> {
    /// The guard, also when a thread panicked while holding the lock.
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> Locked<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_panic_while_locked_does_not_stop_the_next_thread() {
        let m = Arc::new(Mutex::new(1));
        let other = m.clone();
        let _ = std::thread::spawn(move || {
            let _guard = other.locked();
            panic!("on purpose");
        })
        .join();
        assert!(m.is_poisoned());
        *m.locked() += 1;
        assert_eq!(*m.locked(), 2);
    }
}
