#![cfg(feature = "checkpoint")]
#![deny(warnings, rust_2018_idioms)]

use loom::sync::atomic::AtomicUsize;
use loom::sync::Arc;
use loom::thread;

use std::sync::atomic::Ordering::SeqCst;

fn two_threads() {
    let a = Arc::new(AtomicUsize::new(0));
    let b = a.clone();
    let th = thread::spawn(move || b.fetch_add(1, SeqCst));
    a.fetch_add(1, SeqCst);
    th.join().unwrap();
}

fn builder(file: &std::path::Path) -> loom::model::Builder {
    let mut builder = loom::model::Builder::new();
    builder.checkpoint_file(file.to_str().unwrap());
    builder.checkpoint_interval = 1;
    builder
}

fn checkpoint_path(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "loom-checkpoint-{}-{}.json",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn resume_from_own_checkpoint() {
    let file = checkpoint_path("resume");
    builder(&file).check(two_threads);
    assert!(file.exists());
    builder(&file).check(two_threads);
    std::fs::remove_file(&file).unwrap();
}

// A checkpoint written by another model used to make the model panic with an
// index out of bounds, or spin forever, instead of saying what was wrong.
#[test]
#[should_panic(expected = "checkpoint file")]
fn checkpoint_from_another_model() {
    let file = checkpoint_path("other");
    builder(&file).check(two_threads);
    builder(&file).check(|| {});
}
