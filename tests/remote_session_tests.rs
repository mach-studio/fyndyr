use fyndyr::hosts::remote_session::*;
use std::sync::{Arc, Mutex};
use std::thread;

#[test]
fn test_an_unlocked_value_is_described() {
    let mutex = Mutex::new("SSH-2.0-OpenSSH_9.6".to_string());

    assert_eq!(describe_locked(&mutex, |s| s.len()), "19");
}

#[test]
fn test_a_value_locked_by_this_thread_is_not_waited_for() {
    let mutex = Mutex::new(1);
    let _held = mutex.lock().unwrap();

    assert_eq!(describe_locked(&mutex, |n| *n), "<locked>");
}

#[test]
fn test_a_poisoned_lock_is_described_without_panicking() {
    let mutex = Arc::new(Mutex::new(1));
    let held = mutex.clone();
    let _ = thread::spawn(move || {
        let _guard = held.lock().unwrap();
        panic!("poisoning the lock on purpose");
    })
    .join();

    assert!(mutex.is_poisoned());
    assert_eq!(describe_locked(&mutex, |n| *n), "<poisoned>");
}
