use blitz_shell::{BlitzShellEvent, BlitzShellProxy};
use blitz_traits::{
    navigation::{NavigationOptions, NavigationProvider},
    net::{Method, Url},
};

use crate::DioxusNativeEvent;

pub(crate) struct DioxusNativeNavigationProvider {
    proxy: BlitzShellProxy,
}

impl DioxusNativeNavigationProvider {
    pub(crate) fn new(proxy: BlitzShellProxy) -> Self {
        Self { proxy }
    }
}

pub(crate) fn open_external_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https" | "mailto") {
        return false;
    }
    match webbrowser::open(url.as_str()) {
        Ok(()) => true,
        Err(_err) => {
            #[cfg(feature = "tracing")]
            tracing::error!("Failed to open URL: {}", _err);
            false
        }
    }
}

impl NavigationProvider for DioxusNativeNavigationProvider {
    fn navigate_to(&self, options: NavigationOptions) {
        if options.method != Method::GET {
            return;
        }
        match options.url.scheme() {
            "dioxus" => {
                let route = &options.url[url::Position::BeforePath..];
                let route = if route.starts_with('/') {
                    route.to_string()
                } else {
                    format!("/{route}")
                };
                self.proxy.send_event(BlitzShellEvent::embedder_event(
                    DioxusNativeEvent::Navigate {
                        source_document: options.source_document,
                        route,
                    },
                ));
            }
            "http" | "https" | "mailto" => {
                open_external_url(&options.url);
            }
            _ => {}
        }
    }
}
