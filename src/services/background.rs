use futures::channel::oneshot;
use std::future::Future;

/// Runs `work` on a new thread; the future resolves to its result, or `None` if it panicked.
pub fn on_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Option<T>> {
    let (tx, rx) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    async move { rx.await.ok() }
}
