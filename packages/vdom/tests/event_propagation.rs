use dioxus_core::prelude::*;
use dioxus_renderer_oracle::RendererOracle;
use dioxus_vdom::{RenderTargetId, ScopeId};
use std::{any::Any, rc::Rc, sync::Mutex};

static CLICKS: Mutex<usize> = Mutex::new(0);
static CLICK_ORDER: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

fn click_event() -> Event<dyn Any> {
    Event::new(
        Rc::new(PlatformEventData::new(Box::<SerializedMouseData>::default())) as Rc<dyn Any>,
        true,
    )
}

#[test]
fn events_propagate() {
    set_event_converter(Box::new(dioxus_core::html::SerializedHtmlEventConverter));
    *CLICKS.lock().unwrap() = 0;

    fn app() -> Element {
        rsx! {
            div { onclick: move |_| {
                    println!("top clicked");
                    *CLICKS.lock().unwrap() += 1;
                },
                {vec![
                    rsx! {
                        problematic_child {}
                    }
                ].into_iter()}
            }
        }
    }

    fn problematic_child() -> Element {
        rsx! {
            button { onclick: move |evt: MouseEvent| {
                    println!("bottom clicked");
                    let mut clicks = CLICKS.lock().unwrap();
                    if *clicks == 3 {
                        evt.stop_propagation();
                    } else {
                        *clicks += 1;
                    }
                } }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);

    // 1. A click on the top-level div fires the outer handler, so CLICKS = 1.
    let target = oracle.element_id_by_tag("div");
    dom.runtime().handle_event("click", click_event(), target);
    assert_eq!(*CLICKS.lock().unwrap(), 1);

    dom.mark_dirty(ScopeId::APP);
    oracle.render(&mut dom);

    // 2. A click on the inner button propagates to the outer div, so CLICKS = 3.
    let target = oracle.element_id_by_tag("button");
    dom.runtime().handle_event("click", click_event(), target);
    assert_eq!(*CLICKS.lock().unwrap(), 3);

    dom.mark_dirty(ScopeId::APP);
    oracle.render(&mut dom);

    // 3. Stop-propagation in the button blocks the outer handler, so CLICKS stays at 3.
    let target = oracle.element_id_by_tag("button");
    dom.runtime().handle_event("click", click_event(), target);
    assert_eq!(*CLICKS.lock().unwrap(), 3);

    dom.mark_dirty(ScopeId::APP);
    oracle.render(&mut dom);
}

#[test]
fn nested_listeners_in_one_vnode_bubble_from_target_first() {
    set_event_converter(Box::new(dioxus_core::html::SerializedHtmlEventConverter));
    CLICK_ORDER.lock().unwrap().clear();

    fn app() -> Element {
        rsx! {
            div {
                onclick: move |_| {
                    CLICK_ORDER.lock().unwrap().push("parent");
                },
                button {
                    onclick: move |evt: MouseEvent| {
                        CLICK_ORDER.lock().unwrap().push("child");
                        evt.stop_propagation();
                    }
                }
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);

    let target = oracle.element_id_by_tag("button");
    dom.runtime().handle_event("click", click_event(), target);

    let order = CLICK_ORDER.lock().unwrap();
    assert_eq!(&*order, &["child"]);
}

#[test]
fn capture_runs_before_bubble_and_can_stop_propagation() {
    type Trace = Rc<std::cell::RefCell<Vec<&'static str>>>;
    set_event_converter(Box::new(dioxus_core::html::SerializedHtmlEventConverter));

    fn app((trace, stop): (Trace, bool)) -> Element {
        use_hook(|| provide_context(trace.clone()));
        let root = trace.clone();
        let bubble = trace;
        rsx! {
            main {
                onclick: capture move |event| {
                    root.borrow_mut().push("capture root");
                    if stop { event.stop_propagation(); }
                },
                article {
                    onclick: move |_| bubble.borrow_mut().push("bubble parent"),
                    Child {}
                }
            }
        }
    }

    #[component]
    fn Child() -> Element {
        let capture: Trace = consume_context();
        let bubble = capture.clone();
        rsx! {
            div {
                onclick: passive capture move |event| {
                    event.prevent_default();
                    capture.borrow_mut().push("capture child");
                },
                button { onclick: move |_| bubble.borrow_mut().push("target") }
            }
        }
    }

    for (bubbles, stop, expected) in [
        (
            true,
            false,
            &["capture root", "capture child", "target", "bubble parent"][..],
        ),
        (
            false,
            false,
            &["capture root", "capture child", "target"][..],
        ),
        (true, true, &["capture root"][..]),
        (false, true, &["capture root"][..]),
    ] {
        let trace = Trace::default();
        let mut dom = VirtualDom::new_with_props(app, (trace.clone(), stop));
        let mut oracle = RendererOracle::new();
        oracle.rebuild(&mut dom);
        let target = oracle.element_id_by_tag("button");
        let event = Event::new(click_event().data, bubbles);
        dom.runtime().handle_event("click", event.clone(), target);
        assert_eq!(&*trace.borrow(), expected);
        assert!(
            event.default_action_enabled(),
            "passive capture canceled the event"
        );
        assert_eq!(event.propagation_stopped(), stop);

        if bubbles && !stop {
            trace.borrow_mut().clear();
            let runtime = dom.runtime();
            runtime.handle_event_phase_for_target(
                RenderTargetId::ROOT,
                "click",
                click_event(),
                target,
                Some(true),
            );
            assert_eq!(&*trace.borrow(), &["capture root", "capture child"]);
            runtime.handle_event_phase_for_target(
                RenderTargetId::ROOT,
                "click",
                click_event(),
                target,
                Some(false),
            );
            assert_eq!(&*trace.borrow(), expected);
        }
    }
}
