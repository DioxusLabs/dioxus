#![cfg(all(not(target_family = "wasm"), not(feature = "tokio")))]

use dioxus::prelude::*;
use dioxus_timers::{sleep, use_debounce, use_interval, use_timeout};
use futures::{FutureExt, StreamExt, channel::mpsc, executor::block_on, select};
use std::time::{Duration, Instant};

#[test]
fn sleep_works_without_a_tokio_runtime() {
    let duration = Duration::from_millis(10);
    let start = Instant::now();
    block_on(sleep(duration));
    assert!(start.elapsed() >= duration);
    block_on(sleep(Duration::ZERO));
}

#[test]
fn timer_hooks_work_without_a_tokio_runtime() {
    let period = Duration::from_millis(10);
    let (sender, mut receiver) = mpsc::unbounded();
    let start = Instant::now();
    let mut dom = VirtualDom::new_with_props(
        |(sender, period): (mpsc::UnboundedSender<&'static str>, Duration)| {
            let timeout = use_timeout(period, {
                let sender = sender.clone();
                move |value| sender.unbounded_send(value).unwrap()
            });
            let mut debounce = use_debounce(period, {
                let sender = sender.clone();
                move |value| sender.unbounded_send(value).unwrap()
            });
            use_interval(period, move |()| sender.unbounded_send("interval").unwrap());
            use_hook(move || {
                timeout.action("cancelled timeout").cancel();
                timeout.action("timeout");
                debounce.action("superseded debounce");
                debounce.action("debounce");
            });
            rsx! {}
        },
        (sender, period),
    );
    dom.rebuild_in_place();

    block_on(async {
        let mut callbacks = Vec::new();
        let deadline = sleep(Duration::from_secs(2)).fuse();
        futures::pin_mut!(deadline);
        while !["timeout", "debounce", "interval"]
            .iter()
            .all(|name| callbacks.contains(name))
        {
            select! {
                _ = dom.wait_for_work().fuse() => {
                    dom.render_immediate(&mut dioxus_vdom::NoOpMutations);
                },
                event = receiver.next().fuse() => {
                    let name = event.unwrap();
                    assert!(start.elapsed() >= period);
                    assert!(matches!(name, "timeout" | "debounce" | "interval"), "{name}");
                    callbacks.push(name);
                },
                _ = deadline => panic!("timer hooks did not fire: {callbacks:?}"),
            }
        }
    });
}
