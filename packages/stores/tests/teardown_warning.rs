//! Regression test for <https://github.com/DioxusLabs/dioxus/issues/6186>.
//!
//! Removing a component that reads a store must not emit the "Copy Value ... is not a
//! descendant of the owning scope" warning when the removal is driven by a scope above the
//! store's owner (for example the desktop window's portal).

use dioxus_core::prelude::*;
use std::{
    io::Write,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn removing_store_reader_from_ancestor_does_not_warn() {
    #[derive(Debug, Clone, PartialEq)]
    enum Test {
        Test,
    }

    static SHOW: GlobalSignal<bool> = Signal::global(|| true);

    fn app() -> Element {
        rsx! {
            if SHOW() {
                Owner {}
            }
        }
    }

    #[component]
    fn Owner() -> Element {
        let data = use_store(|| Test::Test);
        rsx! {
            Reader { data }
        }
    }

    #[component]
    fn Reader(data: Store<Test>) -> Element {
        rsx! {
            button { class: if data() == Test::Test { "selected" } }
        }
    }

    let logs = Captured::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();

    tracing::subscriber::with_default(subscriber, || {
        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();

        // `Owner` (which owns the store) and its `Reader` child are removed while the root
        // scope, an ancestor of the store's owner, is on the scope stack.
        dom.in_scope(ScopeId::APP, || *SHOW.write() = false);
        dom.render_immediate_to_vec();
    });

    let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(
        !logs.contains("not a descendant of the owning scope"),
        "unexpected scope warning:\n{logs}"
    );
}
