#![deny(warnings, rust_2018_idioms)]

use loom::sync::atomic::AtomicUsize;
use loom::thread;

use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::Arc;

loom::lazy_static! {
    static ref A: AtomicUsize = AtomicUsize::new(0);
    static ref NO_LEAK: loom::sync::Arc<usize> = Default::default();
    static ref ARC_WITH_SLOW_CONSTRUCTOR: loom::sync::Arc<usize> = { thread::yield_now(); Default::default() };
}

loom::thread_local! {
    static B: usize = A.load(Relaxed);
}

#[test]
#[should_panic]
fn lazy_static_arc_shutdown() {
    loom::model(|| {
        // note that we are not waiting for this thread,
        // so it may access the static during shutdown,
        // which is not okay.
        thread::spawn(|| {
            assert_eq!(**NO_LEAK, 0);
        });
    });
}

#[test]
fn lazy_static_arc_race() {
    loom::model(|| {
        let jh = thread::spawn(|| {
            assert_eq!(**ARC_WITH_SLOW_CONSTRUCTOR, 0);
        });
        assert_eq!(**ARC_WITH_SLOW_CONSTRUCTOR, 0);

        jh.join().unwrap();
    });
}

#[test]
fn lazy_static_arc_doesnt_leak() {
    loom::model(|| {
        assert_eq!(**NO_LEAK, 0);
    });
}

#[test]
fn legal_load_after_lazy_static() {
    loom::model(|| {
        let t1 = thread::spawn(|| {
            B.try_with(|h| *h).unwrap_or_else(|_| A.load(Relaxed));
        });
        let t2 = thread::spawn(|| {
            B.try_with(|h| *h).unwrap_or_else(|_| A.load(Relaxed));
        });
        t1.join().unwrap();
        t2.join().unwrap();
    });
}

#[test]
#[should_panic]
fn invalid_unsync_load_relaxed() {
    loom::model(|| {
        let a = Arc::new(AtomicUsize::new(0));
        let b = a.clone();

        let thread = thread::spawn(move || {
            unsafe { a.unsync_load() };
        });

        b.store(1, Relaxed);

        thread.join().unwrap();
    });
}

#[test]
#[ignore]
#[should_panic]
fn compare_and_swap_reads_old_values() {
    loom::model(|| {
        let a = Arc::new(AtomicUsize::new(0));
        let b = Arc::new(AtomicUsize::new(0));

        let a2 = a.clone();
        let b2 = b.clone();

        let th = thread::spawn(move || {
            a2.store(1, Release);
            b2.compare_and_swap(0, 2, AcqRel);
        });

        b.store(1, Release);
        a.compare_and_swap(0, 2, AcqRel);

        th.join().unwrap();

        let a_val = a.load(Acquire);
        let b_val = b.load(Acquire);

        if a_val == 2 && b_val == 2 {
            panic!();
        }
    });
}

#[test]
fn fetch_add_atomic() {
    loom::model(|| {
        let a1 = Arc::new(AtomicUsize::new(0));
        let a2 = a1.clone();

        let th = thread::spawn(move || a2.fetch_add(1, Relaxed));

        let v1 = a1.fetch_add(1, Relaxed);
        let v2 = th.join().unwrap();

        assert_ne!(v1, v2);
    });
}

#[test]
fn update_atomic() {
    loom::model(|| {
        let a1 = Arc::new(AtomicUsize::new(0));
        let a2 = a1.clone();

        let th = thread::spawn(move || a2.update(Relaxed, Relaxed, |v| v + 1));

        let v1 = a1.update(Relaxed, Relaxed, |v| v + 1);
        let v2 = th.join().unwrap();

        assert_ne!(v1, v2);
        assert_eq!(2, a1.load(Relaxed));
    });
}

// An `unsync_load` performed after a release is not ordered before accesses
// made by a thread that acquired that release.
#[test]
#[should_panic(expected = "Causality violation")]
fn invalid_unsync_load_after_release() {
    loom::model(|| {
        let flag = Arc::new(AtomicUsize::new(0));
        let a = Arc::new(AtomicUsize::new(0));
        let flag2 = flag.clone();
        let a2 = a.clone();

        let thread = thread::spawn(move || {
            flag2.store(1, Release);
            unsafe { a2.unsync_load() };
        });

        if 1 == flag.load(Acquire) {
            a.store(1, Relaxed);
        }

        thread.join().unwrap();
    });
}

// Same as above, with the release done by a fence.
#[test]
#[should_panic(expected = "Causality violation")]
fn invalid_unsync_load_after_release_fence() {
    loom::model(|| {
        let flag = Arc::new(AtomicUsize::new(0));
        let a = Arc::new(AtomicUsize::new(0));
        let flag2 = flag.clone();
        let a2 = a.clone();

        let thread = thread::spawn(move || {
            loom::sync::atomic::fence(Release);
            unsafe { a2.unsync_load() };
            flag2.store(1, Relaxed);
        });

        if 1 == flag.load(Relaxed) {
            loom::sync::atomic::fence(Acquire);
            a.store(1, Relaxed);
        }

        thread.join().unwrap();
    });
}

// Creating an atomic after a release does not order its initialization before
// accesses made by a thread that acquired that release.
#[test]
#[should_panic(expected = "Causality violation")]
fn invalid_atomic_new_after_release() {
    loom::model(|| {
        let flag = Arc::new(AtomicUsize::new(0));
        let ptr = Arc::new(loom::sync::atomic::AtomicPtr::new(std::ptr::null_mut::<
            AtomicUsize,
        >()));
        let flag2 = flag.clone();
        let ptr2 = ptr.clone();

        let thread = thread::spawn(move || {
            flag2.store(1, Release);
            let a = Box::into_raw(Box::new(AtomicUsize::new(0)));
            ptr2.store(a, Relaxed);
        });

        if 1 == flag.load(Acquire) {
            let a = ptr.load(Relaxed);
            if !a.is_null() {
                unsafe { (*a).load(Relaxed) };
            }
        }

        thread.join().unwrap();

        let a = ptr.load(Relaxed);
        drop(unsafe { Box::from_raw(a) });
    });
}

// An `unsync_load` performed before a release is ordered before accesses made
// by a thread that acquired that release.
#[test]
fn unsync_load_before_release() {
    loom::model(|| {
        let flag = Arc::new(AtomicUsize::new(0));
        let a = Arc::new(AtomicUsize::new(0));
        let flag2 = flag.clone();
        let a2 = a.clone();

        let thread = thread::spawn(move || {
            assert_eq!(0, unsafe { a2.unsync_load() });
            flag2.store(1, Release);
        });

        if 1 == flag.load(Acquire) {
            a.store(1, Relaxed);
        }

        thread.join().unwrap();
    });
}
