#![deny(warnings, rust_2018_idioms)]

use loom::sync::atomic::AtomicBool;
use loom::sync::atomic::Ordering::SeqCst;
use loom::sync::{Arc, Mutex};
use loom::thread;

// When an execution fails, the other threads may be suspended while they hold
// values whose destructors access the Loom state. That must not turn the panic
// into an abort.

#[test]
#[should_panic(expected = "the flag is set")]
fn other_thread_holds_lock() {
    loom::model(|| {
        let lock = Arc::new(Mutex::new(()));
        let flag = Arc::new(AtomicBool::new(false));

        let th = thread::spawn({
            let lock = lock.clone();
            let flag = flag.clone();
            move || {
                let _guard = lock.lock().unwrap();
                flag.store(true, SeqCst);
                thread::yield_now();
            }
        });

        assert!(!flag.load(SeqCst), "the flag is set");
        th.join().unwrap();
    });
}

#[test]
#[should_panic(expected = "the flag is set")]
fn main_thread_holds_arc() {
    loom::model(|| {
        let flag = Arc::new(AtomicBool::new(false));

        let th = thread::spawn({
            let flag = flag.clone();
            move || assert!(!flag.load(SeqCst), "the flag is set")
        });

        flag.store(true, SeqCst);
        th.join().unwrap();
    });
}
