//! IDs on the elements that `dioxus-native-dom` creates itself (the `#main` root and
//! `<head>` elements) must be in the null namespace, or `#id` selectors don't match them.

use blitz_dom::{Document, UserAgentStylesheet};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};

fn component(app: fn() -> Element) -> DioxusDocument {
    let config = DocumentConfig {
        ua_stylesheets: vec![UserAgentStylesheet::default_sheet()],
        ..Default::default()
    };
    let mut doc = DioxusDocument::new(VirtualDom::new(app), config);
    doc.initial_build();
    doc
}

#[test]
fn main_root_matches_id_selector() {
    let mut doc = component(|| {
        rsx! {
            style { "html, body, #main {{ margin: 0; height: 100%; }}" }
            div { "Hello" }
        }
    });
    let mut base = doc.inner_mut();
    base.viewport_mut().window_size = (800, 600);
    base.resolve_at_frame_time();

    let id = base.query_selector("#main").unwrap().unwrap();
    assert_eq!(base.get_node(id).unwrap().final_layout().size.height, 600.0);
}

#[test]
fn head_element_matches_id_selector() {
    let mut doc = component(|| rsx! { div {} });
    doc.create_head_element(
        "meta",
        &[("id".to_string(), "head-meta".to_string())],
        &None,
    );

    assert!(
        doc.inner()
            .query_selector("head > #head-meta")
            .unwrap()
            .is_some()
    );
}
