use super::{component, config, node};
use blitz_dom::{Document, NodeId};
use blitz_traits::events::{
    BlitzAnimationEvent, BlitzSelectEvent, BlitzSelectionDirection, BlitzSubmitEvent,
    BlitzTransitionEvent, DomEvent, DomEventData, EventDispatchSource, MouseEventButton,
};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::time::Timestamp;
use dioxus::prelude::*;
use dioxus_html::{FormValue, PointerInteraction, input_data::MouseButton};
use dioxus_native_dom::DioxusDocument;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn queue_event(doc: &mut DioxusDocument, target: NodeId, data: DomEventData) {
    doc.inner_mut().queue_event(DomEvent::new(
        target,
        data,
        EventDispatchSource::UserAgent,
        Timestamp::ZERO,
    ));
}

#[test]
fn dioxus_onchange_bubbles_for_checkbox_and_radio_value_changes() {
    fn app() -> Element {
        let mut values = use_signal(Vec::<String>::new);
        rsx! {
            div {
                onchange: move |event| values.push(event.value()),
                input { id: "checkbox", r#type: "checkbox" }
                input { id: "radio", r#type: "radio", name: "group" }
                input { id: "disabled", r#type: "checkbox", disabled: true }
            }
            output { id: "values", {values().join(", ")} }
        }
    }

    let mut doc = component(app);
    for (selector, expected) in [
        ("#checkbox", "true"),
        ("#checkbox", "true, false"),
        ("#radio", "true, false, true"),
        ("#radio", "true, false, true"),
        ("#disabled", "true, false, true"),
    ] {
        let target = node(&doc.inner(), selector);
        let pointer = doc
            .inner()
            .get_node(target)
            .unwrap()
            .synthetic_click_event_data(Default::default());
        queue_event(&mut doc, target, DomEventData::Click(pointer));
        doc.poll(None);

        let base = doc.inner();
        let seen = base
            .get_node(node(&base, "#values"))
            .unwrap()
            .text_content();
        assert_eq!(seen, expected, "{selector}");
    }
}

#[test]
fn dioxus_receives_auxclick_and_css_event_data() {
    fn app() -> Element {
        let mut button = use_signal(|| None);
        let mut animation = use_signal(|| None);
        let mut transition = use_signal(String::new);
        rsx! {
            div {
                id: "target",
                onauxclick: move |event| button.set(event.trigger_button()),
                onanimationstart: move |event| animation.set(Some((
                    event.animation_name(), event.pseudo_element(), event.elapsed_time()
                ))),
                ontransitionend: move |event| transition.set(format!("{:?}", event.data())),
                "{button():?} {animation():?} {transition}"
            }
        }
    }

    let mut doc = component(app);
    let target = node(&doc.inner(), "#target");
    let mut pointer = doc
        .inner()
        .get_node(target)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    pointer.button = MouseEventButton::Auxiliary;
    for data in [
        DomEventData::AuxClick(pointer),
        DomEventData::AnimationStart(BlitzAnimationEvent {
            animation_name: "fade".into(),
            pseudo_element: "::before".into(),
            elapsed_time: 0.5,
        }),
        DomEventData::TransitionEnd(BlitzTransitionEvent {
            property_name: "opacity".into(),
            pseudo_element: String::new(),
            elapsed_time: 1.0,
        }),
    ] {
        queue_event(&mut doc, target, data);
    }
    doc.poll(None);

    let seen = doc.inner().get_node(target).unwrap().text_content();
    let button = Some(MouseButton::Auxiliary);
    assert_eq!(
        seen,
        format!(
            r#"{button:?} Some(("fade", "::before", 0.5)) TransitionData {{ property_name: "opacity", pseudo_element: "", elapsed_time: 1.0 }}"#
        )
    );
}

#[test]
fn dioxus_receives_selection_data_only_for_text_controls() {
    fn app() -> Element {
        let mut events = use_signal(Vec::<String>::new);
        rsx! {
            input {
                id: "input",
                value: "a🦀b",
                onselect: move |event| {
                    let selection = event.selection().unwrap();
                    events.push(format!("{:?} {:?}", selection.range(), selection.direction()));
                },
                onselectionchange: move |event| {
                    assert!(event.selection().unwrap().range().is_empty());
                    events.push("caret".into());
                },
            }
            div {
                id: "other",
                onselectionchange: move |event| {
                    assert!(event.selection().is_none());
                    events.push("no text control".into());
                },
            }
            output { id: "events", {events().join(", ")} }
        }
    }

    let mut doc = component(app);
    let input = node(&doc.inner(), "#input");
    let other = node(&doc.inner(), "#other");
    queue_event(
        &mut doc,
        input,
        DomEventData::Select(BlitzSelectEvent {
            utf8_range: (1..5).into(),
            utf16_range: (1..3).into(),
            direction: BlitzSelectionDirection::Backward,
        }),
    );
    queue_event(&mut doc, input, DomEventData::SelectionChange);
    queue_event(&mut doc, other, DomEventData::SelectionChange);
    doc.poll(None);

    let base = doc.inner();
    let seen = base
        .get_node(node(&base, "#events"))
        .unwrap()
        .text_content();
    assert_eq!(seen, "1..3 Backward, caret, no text control");
}

#[test]
fn dioxus_dispatches_distinct_non_bubbling_load_and_error_events() {
    fn app() -> Element {
        let mut events = use_signal(Vec::<&'static str>::new);
        rsx! {
            div {
                onload: move |_| events.push("parent load"),
                onerror: move |_| events.push("parent error"),
                img {
                    id: "image",
                    onload: move |_| events.push("load"),
                    onerror: move |_| events.push("error"),
                }
            }
            output { id: "events", {events().join(", ")} }
        }
    }

    let mut doc = component(app);
    let target = node(&doc.inner(), "#image");
    queue_event(&mut doc, target, DomEventData::Load);
    queue_event(&mut doc, target, DomEventData::Error);
    doc.poll(None);

    let base = doc.inner();
    let seen = base
        .get_node(node(&base, "#events"))
        .unwrap()
        .text_content();
    assert_eq!(seen, "load, error");
}

#[derive(Default)]
struct NavigationCount(AtomicUsize);

impl NavigationProvider for NavigationCount {
    fn navigate_to(&self, _: NavigationOptions) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn dioxus_onsubmit_receives_form_entries_and_can_prevent_navigation() {
    fn app() -> Element {
        rsx! {
            form {
                id: "filled",
                action: "/submit",
                onsubmit: move |event| {
                    event.prevent_default();
                    assert_eq!(event.get_first("q"), Some(FormValue::Text("blitz".into())));
                    assert_eq!(event.get_first("disabled"), None);
                },
                input { name: "q", value: "blitz" }
                input { name: "disabled", value: "ignored", disabled: true }
            }
            form {
                id: "empty",
                action: "/submit",
                onsubmit: move |event| assert!(event.values().is_empty()),
            }
        }
    }

    let navigation = Arc::new(NavigationCount::default());
    let mut doc = DioxusDocument::new(
        VirtualDom::new(app),
        dioxus_native_dom::DocumentConfig {
            base_url: Some("https://example.com/".into()),
            navigation_provider: Some(navigation.clone()),
            ..config()
        },
    );
    doc.initial_build();

    let filled = node(&doc.inner(), "#filled");
    let empty = node(&doc.inner(), "#empty");
    queue_event(
        &mut doc,
        filled,
        DomEventData::Submit(BlitzSubmitEvent { submitter: None }),
    );
    doc.poll(None);
    assert_eq!(navigation.0.load(Ordering::Relaxed), 0);

    queue_event(
        &mut doc,
        empty,
        DomEventData::Submit(BlitzSubmitEvent { submitter: None }),
    );
    doc.poll(None);
    assert_eq!(navigation.0.load(Ordering::Relaxed), 1);
}
