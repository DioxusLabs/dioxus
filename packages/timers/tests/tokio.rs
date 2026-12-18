#![cfg(all(not(target_family = "wasm"), feature = "tokio"))]

use std::time::Duration;
use tokio::{runtime::Builder, time::Instant};

#[test]
fn sleep_uses_tokio_clock() {
    Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap()
        .block_on(async {
            let duration = Duration::from_millis(10);
            let start = Instant::now();
            dioxus_timers::sleep(duration).await;
            assert_eq!(start.elapsed(), duration);
        });
}

#[test]
#[should_panic(expected = "timers are disabled")]
fn tokio_feature_requires_time_enabled() {
    Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(dioxus_timers::sleep(Duration::from_millis(1)));
}
