//! # Dioxus Timers
//!
//! Cross-platform timing utilities for your Dioxus apps.
//!
//! We currently offer:
//! - [`use_timeout`]
//! - [`use_debounce`]
//! - [`use_interval`]
//! - and [`sleep`]
//!
//! Native timers use `futures-timer` by default and do not require a Tokio runtime.
//! The `tokio` feature switches native timers to `tokio::time`, which requires an
//! entered Tokio runtime with time enabled. Wasm always uses browser timers.
#![warn(missing_docs)]

use std::time::Duration;

mod interval;
pub use interval::{UseInterval, use_interval};

mod debounce;
pub use debounce::{UseDebounce, use_debounce};

mod timeout;
pub use timeout::{TimeoutHandle, UseTimeout, use_timeout};

/// Pause the current task for the specified duration.
///
/// # Examples
/// ```rust
/// use std::time::Duration;
/// use dioxus::prelude::*;
///
/// #[component]
/// pub fn App() -> Element {
///     let mut has_slept = use_signal(|| false);
///
///     use_effect(move || {
///         spawn(async move {
///             dioxus_timers::sleep(Duration::from_secs(3)).await;
///             has_slept.set(true);
///         });
///     });
///
///     rsx! {
///         "I have slept: {has_slept}"
///     }
/// }
/// ```
pub async fn sleep(duration: Duration) {
    #[cfg(all(not(target_family = "wasm"), feature = "tokio"))]
    tokio::time::sleep(duration).await;

    #[cfg(all(not(target_family = "wasm"), not(feature = "tokio")))]
    futures_timer::Delay::new(duration).await;

    #[cfg(target_family = "wasm")]
    gloo_timers::future::sleep(duration).await;
}
