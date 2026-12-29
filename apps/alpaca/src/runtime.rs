//! One Tokio runtime for UI-side blocking work.
//!
//! The shell used to build a short-lived current-thread runtime at each call
//! site. One shared multi-thread runtime keeps the thread model in one place and
//! lets the worker caches, DNS and connection pools be reused.

use std::future::Future;
use std::sync::OnceLock;
use tokio::runtime::Runtime;

/// The process-wide runtime for work the UI waits on.
pub(crate) fn shared() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("alpa-runtime")
            .build()
            .expect("build the UI runtime")
    })
}

/// Run a future to completion on the shared runtime.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    shared().block_on(future)
}
