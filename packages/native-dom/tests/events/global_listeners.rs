//! `use_window_listener!` and `use_document_listener!` run around the element handlers of
//! an event and can cancel its default action.

use super::{component, node};
use blitz_dom::Document;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use blitz_traits::shell::Viewport;
use blitz_traits::time::Timestamp;
use dioxus::prelude::*;
use dioxus_native_dom::DioxusDocument;
use keyboard_types::{Code, Key, Location, Modifiers};

fn text(doc: &DioxusDocument, selector: &str) -> String {
    let base = doc.inner();
    base.get_node(node(&base, selector)).unwrap().text_content()
}

fn type_a(doc: &mut DioxusDocument) {
    let input = node(&doc.inner(), "input");
    doc.inner_mut().set_focus_to(input);
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(BlitzKeyEvent {
        key: Key::Character("a".into()),
        code: Code::KeyA,
        modifiers: Modifiers::empty(),
        location: Location::Standard,
        is_auto_repeating: false,
        is_composing: false,
        state: KeyState::Pressed,
        text: Some("a".into()),
    })));
    doc.poll(None);
}

fn press(doc: &mut DioxusDocument, selector: &str) {
    let pointer = {
        let base = doc.inner();
        base.get_node(node(&base, selector))
            .unwrap()
            .synthetic_click_event_data(Default::default())
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(pointer)));
    doc.poll(None);
}

#[component]
fn Typing(passive: bool) -> Element {
    let mut keys = use_signal(|| 0);
    let mut value = use_signal(String::new);
    use_window_listener!(keydown, move |event| {
        keys += 1;
        event.prevent_default();
    }, passive: passive);
    rsx! {
        input { oninput: move |event| value.set(event.value()) }
        div { id: "keys", "{keys}" }
        div { id: "value", "{value}" }
    }
}

#[test]
fn a_window_keydown_listener_cancels_typing() {
    let mut doc = component(|| rsx! { Typing { passive: false } });
    doc.poll(None);
    type_a(&mut doc);
    assert_eq!(text(&doc, "#keys"), "1");
    assert_eq!(text(&doc, "#value"), "");
}

#[test]
fn a_passive_listener_cannot_cancel() {
    let mut doc = component(|| rsx! { Typing { passive: true } });
    doc.poll(None);
    type_a(&mut doc);
    assert_eq!(text(&doc, "#keys"), "1");
    assert_eq!(text(&doc, "#value"), "a");
}

fn phases() -> Element {
    let mut log = use_signal(Vec::<&'static str>::new);
    let mut mounted = use_signal(|| true);
    use_window_listener!(pointerdown, move |_| log.push("window"));
    use_document_listener!(pointerdown, move |_| log.push("document"));
    use_document_listener!(pointerdown, move |_| log.push("document capture"), capture: true);
    use_window_listener!(pointerdown, move |_| log.push("window capture"), capture: true);
    rsx! {
        div {
            id: "target",
            style: "width: 100px; height: 100px",
            onpointerdown: move |_| log.push("element"),
        }
        div {
            id: "stopper",
            style: "width: 100px; height: 100px",
            onpointerdown: move |event| {
                event.stop_propagation();
                mounted.set(false);
            },
        }
        if mounted() {
            Unmounted {}
        }
        div { id: "log", {log.read().join(", ")} }
    }
}

#[component]
fn Unmounted() -> Element {
    let mut count = use_signal(|| 0);
    use_document_listener!(pointerdown, move |_| count += 1, capture: true);
    rsx! { div { id: "count", "{count}" } }
}

#[test]
fn listeners_run_in_capture_and_bubble_order_around_element_handlers() {
    let mut doc = component(phases);
    doc.poll(None);

    press(&mut doc, "#target");
    assert_eq!(
        text(&doc, "#log"),
        "window capture, document capture, element, document, window"
    );
    assert_eq!(text(&doc, "#count"), "1");

    // Stopping propagation in an element handler keeps the event from bubbling to the
    // document and the window. The handler also unmounts a component, detaching its listener.
    press(&mut doc, "#stopper");
    assert_eq!(
        text(&doc, "#log"),
        "window capture, document capture, element, document, window, window capture, document capture"
    );
    press(&mut doc, "#target");
    assert!(doc.inner().query_selector("#count").unwrap().is_none());
    assert!(text(&doc, "#log").ends_with("document capture, element, document, window"));
}

#[test]
fn a_window_resize_listener_reports_the_viewport_size() {
    fn app() -> Element {
        let mut size = use_signal(String::new);
        use_window_listener!(resize, move |event| {
            size.set(format!("{}x{}", event.width(), event.height()));
        });
        rsx! {
            div { id: "size", "{size}" }
        }
    }

    let mut doc = component(app);
    doc.poll(None);
    assert_eq!(text(&doc, "#size"), "");

    let viewport = doc.inner().viewport().clone();
    doc.inner_mut().set_viewport(Viewport::new(
        600,
        300,
        viewport.hidpi_scale,
        viewport.color_scheme,
    ));
    doc.resolve_and_settle(Timestamp::ZERO, None);
    assert_eq!(text(&doc, "#size"), "600x300");
}
