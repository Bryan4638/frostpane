//! Notification observers and the main-thread repeating timer, each removed
//! when its guard drops.

use block2::RcBlock;
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue, NSRunLoop, NSRunLoopCommonModes,
    NSString, NSTimer,
};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Block observers on notification centers, delivered on the main queue.
#[derive(Default)]
pub struct Observers {
    list: Vec<(Retained<NSNotificationCenter>, Token)>,
}

impl Observers {
    /// Calls `f` with the notification's name for every `name` posted to
    /// `center`. `f` runs on the main thread (main operation queue).
    pub fn add(&mut self, center: &NSNotificationCenter, name: &str, f: impl Fn(&str) + 'static) {
        let block = RcBlock::new(move |n: NonNull<NSNotification>| {
            // SAFETY: the center passes a live notification for the call.
            let n = unsafe { n.as_ref() };
            f(&n.name().to_string());
        });
        let ns = NSString::from_str(name);
        let queue = NSOperationQueue::mainQueue();
        // SAFETY: `obj` is nil and the queue is the main queue, so the block
        // (which holds main-thread-only state) only ever runs on the main thread.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(&ns), None, Some(&queue), &block) };
        self.list.push((center.retain(), token));
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

impl Drop for Observers {
    fn drop(&mut self) {
        for (center, token) in self.list.drain(..) {
            // SAFETY: `token` was returned by this center's addObserver call.
            unsafe { center.removeObserver(token.as_ref()) };
        }
    }
}

type Tick = RcBlock<dyn Fn(NonNull<NSTimer>)>;

/// A repeating `NSTimer` on the main run loop in the common modes, so it also
/// fires while a menu is tracking. Invalidated on drop.
pub struct Timer {
    timer: RefCell<Retained<NSTimer>>,
    block: Tick,
    every_ms: Cell<u32>,
}

impl Timer {
    /// Must run on the main thread: the timer joins the current run loop.
    pub fn start(every_ms: u32, tick: Box<dyn FnMut()>) -> Timer {
        let tick = RefCell::new(tick);
        let block: Tick = RcBlock::new(move |_: NonNull<NSTimer>| {
            // Skip a tick instead of re-entering one that runs a nested loop.
            if let Ok(mut t) = tick.try_borrow_mut() {
                t();
            }
        });
        let timer = RefCell::new(Self::schedule(&block, every_ms));
        Timer { timer, block, every_ms: Cell::new(every_ms) }
    }

    fn schedule(block: &Tick, every_ms: u32) -> Retained<NSTimer> {
        let secs = f64::from(every_ms.max(1)) / 1000.0;
        // SAFETY: the timer is added to the current (main) run loop below, so
        // the non-Send block only runs on this thread.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(secs, true, block) };
        // Some slack lets the OS coalesce wake-ups.
        timer.setTolerance(secs * 0.1);
        // SAFETY: plain run-loop registration with the documented mode constant.
        unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        timer
    }

    /// Changes the period (main thread; also from inside the tick). An
    /// `NSTimer` keeps the interval it was made with, so a new one takes over
    /// and first fires one new period from now.
    pub fn pace(&self, every_ms: u32) {
        if self.every_ms.replace(every_ms) != every_ms {
            self.timer.replace(Self::schedule(&self.block, every_ms)).invalidate();
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.timer.borrow().invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSDate;
    use std::rc::Rc;

    /// Runs this thread's run loop for `secs` and returns the ticks it saw.
    fn run(count: &Rc<Cell<u32>>, secs: f64) -> u32 {
        let before = count.get();
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(secs));
        count.get() - before
    }

    #[test]
    fn pace_changes_the_period_both_ways() {
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let timer = Timer::start(100, Box::new(move || seen.set(seen.get() + 1)));
        let slow = run(&count, 0.45);
        assert!((2..=5).contains(&slow), "100 ms: {slow} ticks in 0.45 s");
        timer.pace(10);
        let fast = run(&count, 0.45);
        assert!(fast >= 20, "10 ms: {fast} ticks in 0.45 s");
        timer.pace(100);
        let slow = run(&count, 0.45);
        assert!((2..=5).contains(&slow), "back to 100 ms: {slow} ticks in 0.45 s");
        drop(timer);
        assert_eq!(run(&count, 0.25), 0, "a dropped timer is silent");
    }
}
