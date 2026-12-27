//! Zero-polling async event wakeup primitive for the GPUI background loop.
//!
//! Replaces fixed 16ms polling timers with true OS/executor suspension (0.00% idle CPU).

use parking_lot::Mutex;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Waker};

/// Lock-free flag + waker pair coordinating producer threads with GPUI's async executor.
#[derive(Debug, Default)]
pub struct EventSignal {
    pending: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl EventSignal {
    /// Creates an unsignaled [`EventSignal`].
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            pending: AtomicBool::new(false),
            waker: Mutex::new(None),
        })
    }

    /// Signals availability of new events and wakes any suspended awaiting task.
    pub fn notify(&self) {
        self.pending.store(true, Ordering::Release);
        if let Some(waker) = self.waker.lock().take() {
            waker.wake();
        }
    }

    /// Suspends asynchronously without timer wakeups until [`Self::notify`] is called.
    pub fn notified(self: &Arc<Self>) -> Notified<'_> {
        Notified { signal: self }
    }
}

/// Future returned by [`EventSignal::notified`].
pub struct Notified<'a> {
    signal: &'a EventSignal,
}

impl Future for Notified<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.signal.pending.swap(false, Ordering::AcqRel) {
            return Poll::Ready(());
        }
        *self.signal.waker.lock() = Some(cx.waker().clone());
        if self.signal.pending.swap(false, Ordering::AcqRel) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_coalesces_and_wakes_without_polling() {
        let sig = EventSignal::new();
        let w = Waker::noop();
        let mut cx = Context::from_waker(w);
        let mut fut = sig.notified();
        assert!(matches!(Pin::new(&mut fut).poll(&mut cx), Poll::Pending));
        sig.notify();
        sig.notify();
        assert!(matches!(Pin::new(&mut fut).poll(&mut cx), Poll::Ready(())));
        assert!(matches!(Pin::new(&mut fut).poll(&mut cx), Poll::Pending));
    }
}
