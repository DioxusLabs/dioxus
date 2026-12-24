use std::cell::RefCell;
use std::sync::Arc;

use blitz_traits::net::Url;
use dioxus_history::{History, MemoryHistory};

use crate::link_handler::open_external_url;

/// A [`History`] provider for Dioxus Native backed by [`MemoryHistory`] that
/// notifies the router's updater on external navigation (such as plain
/// `<a href>` clicks) and opens external URLs in the system browser.
#[derive(Default)]
pub(crate) struct DioxusNativeHistory {
    inner: MemoryHistory,
    updater: RefCell<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl DioxusNativeHistory {
    #[cfg(test)]
    pub(crate) fn with_prefix(prefix: impl ToString) -> Self {
        Self {
            inner: MemoryHistory::default().with_prefix(prefix),
            updater: RefCell::new(None),
        }
    }

    /// Push a route from an external trigger (such as clicking a plain `<a href>`)
    /// and notify the registered router updater if the route changed.
    pub(crate) fn navigate(&self, route: String) -> bool {
        let route = strip_prefix(self.inner.current_prefix().as_deref(), route);
        if self.inner.current_route() == route {
            return false;
        }
        self.inner.push(route);
        let updater = self.updater.borrow().clone();
        if let Some(updater) = updater {
            updater();
        }
        true
    }
}

fn strip_prefix(prefix: Option<&str>, route: String) -> String {
    let Some(prefix) = prefix else {
        return route;
    };
    let Some(rest) = route.strip_prefix(prefix) else {
        return route;
    };
    if rest.is_empty() {
        "/".to_string()
    } else if rest.starts_with('/') {
        rest.to_string()
    } else if rest.starts_with('?') || rest.starts_with('#') {
        format!("/{rest}")
    } else {
        route
    }
}

impl History for DioxusNativeHistory {
    fn current_route(&self) -> String {
        self.inner.current_route()
    }

    fn current_prefix(&self) -> Option<String> {
        self.inner.current_prefix()
    }

    fn can_go_back(&self) -> bool {
        self.inner.can_go_back()
    }

    fn go_back(&self) {
        self.inner.go_back();
    }

    fn can_go_forward(&self) -> bool {
        self.inner.can_go_forward()
    }

    fn go_forward(&self) {
        self.inner.go_forward();
    }

    fn push(&self, route: String) {
        self.inner.push(route);
    }

    fn replace(&self, path: String) {
        self.inner.replace(path);
    }

    fn external(&self, url: String) -> bool {
        Url::parse(&url).is_ok_and(|url| open_external_url(&url))
    }

    fn updater(&self, callback: Arc<dyn Fn() + Send + Sync>) {
        *self.updater.borrow_mut() = Some(callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn navigate_updates_history_and_invokes_updater() {
        let history = DioxusNativeHistory::default();
        let updates = Arc::new(AtomicUsize::new(0));
        let updates_cb = Arc::clone(&updates);
        history.updater(Arc::new(move || {
            updates_cb.fetch_add(1, Ordering::Relaxed);
        }));

        assert_eq!(history.current_route(), "/");
        assert!(!history.can_go_back());

        assert!(history.navigate("/docs/breadcrumb".to_string()));
        assert_eq!(history.current_route(), "/docs/breadcrumb");
        assert!(history.can_go_back());
        assert_eq!(updates.load(Ordering::Relaxed), 1);

        // Navigating to the current route is a no-op
        assert!(!history.navigate("/docs/breadcrumb".to_string()));
        assert_eq!(updates.load(Ordering::Relaxed), 1);

        // Going back restores the previous route
        history.go_back();
        assert_eq!(history.current_route(), "/");
        assert!(history.can_go_forward());
    }

    #[test]
    fn navigate_strips_prefix_on_boundary() {
        let history = DioxusNativeHistory::with_prefix("/app");

        assert!(history.navigate("/app/docs".to_string()));
        assert_eq!(history.current_route(), "/docs");

        assert!(history.navigate("/app".to_string()));
        assert_eq!(history.current_route(), "/");

        assert!(history.navigate("/app?tab=1".to_string()));
        assert_eq!(history.current_route(), "/?tab=1");

        // Does not strip when prefix is only a partial segment match
        assert!(history.navigate("/app-other".to_string()));
        assert_eq!(history.current_route(), "/app-other");
    }
}
