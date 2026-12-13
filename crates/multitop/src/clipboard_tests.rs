use super::*;

/// The pipe the system arm writes through: a child that reads stdin gets the
/// text and is waited for; a program that cannot start is reported, not a panic.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn pipe_into_feeds_a_started_child_and_reports_one_that_cannot_start() {
    let mut cat = multitop_spawn::command("cat");
    cat.stdout(std::process::Stdio::null());
    assert!(pipe_into(cat, "admin@srv-alpha"), "cat did not start");
    let missing = multitop_spawn::command("/nonexistent/multitop-no-such-clipboard");
    assert!(
        !pipe_into(missing, "x"),
        "a missing program reported as started"
    );
}

/// A poisoned fake drops the copy rather than panicking the key handler.
#[test]
fn a_poisoned_fake_drops_the_copy_without_panicking() {
    let buf: Arc<Mutex<Vec<String>>> = Arc::default();
    let held = Arc::clone(&buf);
    let poisoned = std::thread::spawn(move || {
        let _guard = held.lock().unwrap();
        panic!("poison the fake");
    })
    .join();
    assert!(poisoned.is_err());
    Clipboard::Fake(Arc::clone(&buf)).copy("admin@srv-alpha");
    let copied = buf
        .lock()
        .map_or_else(|e| e.into_inner().clone(), |v| v.clone());
    assert!(copied.is_empty(), "a poisoned fake took a copy: {copied:?}");
}
