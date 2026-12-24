use blitz_shell::{BlitzShellEvent, BlitzShellProxy};
use dioxus_signals::{ReadSignal, ReadableExt, Signal, WritableExt};
use dioxus_vdom::{consume_context, use_hook};
use winit_core::window::{Theme, WindowId};

use crate::DioxusNativeEvent;

/// A light or dark color scheme, as matched by the `prefers-color-scheme` media query
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}

impl From<Theme> for ColorScheme {
    fn from(theme: Theme) -> Self {
        match theme {
            Theme::Light => ColorScheme::Light,
            Theme::Dark => ColorScheme::Dark,
        }
    }
}

impl From<ColorScheme> for Theme {
    fn from(scheme: ColorScheme) -> Self {
        match scheme {
            ColorScheme::Light => Theme::Light,
            ColorScheme::Dark => Theme::Dark,
        }
    }
}

/// The color scheme of a window, provided as a root context
#[derive(Clone)]
pub(crate) struct WindowColorScheme {
    pub(crate) scheme: Signal<ColorScheme>,
    pub(crate) proxy: BlitzShellProxy,
    pub(crate) window: WindowId,
}

impl WindowColorScheme {
    pub(crate) fn update(&self, scheme: ColorScheme) {
        let mut signal = self.scheme;
        if *signal.peek() != scheme {
            signal.set(scheme);
        }
    }
}

/// The color scheme the current window is rendered with.
///
/// This is the system theme unless it is overridden with [`set_color_scheme`], and it drives the
/// `prefers-color-scheme` media query. It updates when the system theme changes on platforms
/// that report it (macOS and Windows), and is [`ColorScheme::Light`] where the system theme
/// can't be read.
pub fn use_color_scheme() -> ReadSignal<ColorScheme> {
    use_hook(|| consume_context::<WindowColorScheme>().scheme.into())
}

/// Override the current window's color scheme, or follow the system theme again with `None`.
pub fn set_color_scheme(scheme: Option<ColorScheme>) {
    let context = consume_context::<WindowColorScheme>();
    context.proxy.send_event(BlitzShellEvent::embedder_event(
        DioxusNativeEvent::SetColorScheme {
            window: context.window,
            scheme,
        },
    ));
}
