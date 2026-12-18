//! Regression test: sleep must work outside any tokio runtime.
//!
//! dioxus executors do not guarantee an entered tokio time context on
//! every native thread (mobile event loops); sleep used to panic there
//! ("there is no reactor running") instead of waiting.

#[test]
fn sleep_works_without_a_tokio_runtime() {
    futures::executor::block_on(async {
        dioxus_timers::sleep(std::time::Duration::from_millis(10)).await;
    });
}
