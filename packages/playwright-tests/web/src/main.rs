// This test is used by playwright configured in the root of the repo

use dioxus::prelude::*;
use wasm_bindgen::prelude::*;

fn app() -> Element {
    let mut num = use_signal(|| 0);
    let mut eval_result = use_signal(String::new);

    rsx! {
        div {
            "hello axum! {num}"
            document::Title { "hello axum! {num}" }
            button { class: "increment-button", onclick: move |_| num += 1, "Increment" }
        }
        svg { circle { cx: 50, cy: 50, r: 40, stroke: "green", fill: "yellow" } }
        div { class: "raw-attribute-div", "raw-attribute": "raw-attribute-value" }
        div { class: "hidden-attribute-div", hidden: true }
        div {
            class: "dangerous-inner-html-div",
            dangerous_inner_html: "<p>hello dangerous inner html</p>"
        }
        input { value: "hello input" }
        div { class: "style-div", color: "red", "colored text" }
        button {
            class: "eval-button",
            onclick: move |_| async move {
                // Make sure normal return values work. Regression test for https://github.com/DioxusLabs/dioxus/issues/3655
                let eval = document::eval(r#"return "hello world";"#);

                let result = eval.await.unwrap();
                assert_eq!(result, "hello world");

                // Make sure dioxus.send/dioxus.recv works
                let mut eval = document::eval(
                    r#"
                        window.document.title = 'Hello from Dioxus Eval!';
                        // Receive and multiply 10 numbers
                        for (let i = 0; i < 10; i++) {
                            let value = await dioxus.recv();
                            dioxus.send(value*2);
                        }
                        dioxus.send("returned eval value");
                    "#,
                );

                // Send 10 numbers
                for i in 0..10 {
                    eval.send(i).unwrap();
                    let value: i32 = eval.recv().await.unwrap();
                    assert_eq!(value, i * 2);
                }

                let result = eval.recv().await;
                if let Ok(serde_json::Value::String(string)) = result {
                    eval_result.set(string);
                }
            },
            "Eval"
        }
        div { class: "eval-result", "{eval_result}" }
        PreventDefault {}
        OnMounted {}
        PointerCapture {}
        WebSysClosure {}
        DocumentElements {}
        MergeStyles {}
        StyleAttributeDropsDeclarations {}
        StyleNamespaceOwnership {}
        StyleNamespaceShorthand {}
        StyleVarShorthand {}
        StyleAttributeRemoval {}
        SelectMultiple {}
    }
}

#[component]
fn PreventDefault() -> Element {
    let mut text = use_signal(|| "View source".to_string());
    rsx! {
        a {
            class: "prevent-default",
            href: "https://github.com/DioxusLabs/dioxus/tree/main/packages/playwright-tests/web",
            onclick: move |evt| {
                evt.prevent_default();
                text.set("Psych!".to_string());
            },
            "{text}"
        }
    }
}

#[component]
fn OnMounted() -> Element {
    let mut mounted_triggered_count = use_signal(|| 0);
    rsx! {
        div {
            class: "onmounted-div",
            onmounted: move |_| {
                mounted_triggered_count += 1;
            },
            "onmounted was called {mounted_triggered_count} times"
        }
    }
}

#[component]
fn PointerCapture() -> Element {
    let mut mounted = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let mut status = use_signal(|| "ready");
    rsx! {
        div {
            id: "pointer-capture",
            onmounted: move |event| mounted.set(Some(event.data())),
            onpointerdown: move |event| async move {
                let element = mounted().unwrap();
                element.set_pointer_capture(event.pointer_id()).await.unwrap();
                status.set("captured");
            },
            onpointermove: move |event| async move {
                if status() == "captured" {
                    let element = mounted().unwrap();
                    element.release_pointer_capture(event.pointer_id()).await.unwrap();
                    status.set("released");
                }
            },
            "{status}"
        }
        div {
            id: "pointer-capture-outside",
            onpointermove: move |_| {
                if status() == "released" {
                    status.set("outside");
                }
            },
            "Outside the capture target"
        }
    }
}

// This component tests attaching an event listener to the document with a web-sys closure
// and effect
#[component]
fn WebSysClosure() -> Element {
    static TRIGGERED: GlobalSignal<bool> = GlobalSignal::new(|| false);
    use_effect(|| {
        let window = web_sys::window().expect("window not available");

        // Assert the component contents have been mounted
        window
            .document()
            .unwrap()
            .get_element_by_id("web-sys-closure-div")
            .expect("Effects should only be run after all contents have bene mounted to the dom");

        // Make sure passing the runtime into the closure works
        let callback = Callback::new(|_| {
            assert!(!dioxus::dioxus_vdom::Runtime::current().vdom_is_rendering());
            *TRIGGERED.write() = true;
        });
        let closure: Closure<dyn Fn()> = Closure::new({
            move || {
                callback(());
            }
        });

        window
            .add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref())
            .expect("Failed to add keydown event listener");

        closure.forget();
    });

    rsx! {
        div {
            id: "web-sys-closure-div",
            if TRIGGERED() {
                "the keydown event was triggered"
            }
        }
    }
}

/// This component tests the document::* elements
#[component]
fn DocumentElements() -> Element {
    rsx! {
        document::Meta { id: "meta-head", name: "testing", data: "dioxus-meta-element" }
        document::Link {
            id: "link-head",
            rel: "stylesheet",
            href: "https://fonts.googleapis.com/css?family=Roboto+Mono"
        }
        document::Stylesheet { id: "stylesheet-head", href: "https://fonts.googleapis.com/css?family=Roboto:300,300italic,700,700italic" }
        document::Script { id: "script-head", async: true, "console.log('hello world');" }
        document::Style { id: "style-head", "body {{ font-family: 'Roboto'; }}" }

        // Test that links with same href but different rel are NOT deduplicated
        // See https://github.com/DioxusLabs/dioxus/issues/5070
        document::Link {
            id: "dedup-preload",
            rel: "preload",
            href: "dedup-test.css",
            r#as: "style",
        }
        document::Link {
            id: "dedup-stylesheet",
            rel: "stylesheet",
            href: "dedup-test.css",
        }

        // Test that links with same href AND same rel ARE deduplicated
        document::Link {
            id: "dedup-first",
            rel: "stylesheet",
            href: "dedup-same.css",
        }
        document::Link {
            id: "dedup-second",
            rel: "stylesheet",
            href: "dedup-same.css",
        }
    }
}

// Regression test for https://github.com/DioxusLabs/dioxus/issues/3887
#[component]
fn MergeStyles() -> Element {
    let px = 100;

    rsx! {
        div {
            id: "merge-styles-div",
            style: "width: {px}px; height: {px}px",
            background_color: "red",
        }
    }
}

// Regression test for https://github.com/DioxusLabs/dioxus/issues/5810
#[component]
fn StyleAttributeDropsDeclarations() -> Element {
    let mut include_background = use_signal(|| true);
    rsx! {
        div {
            id: "style-attribute-div",
            style: if include_background() {
                "color: red; background: blue"
            } else {
                "color: red"
            }
        }
        button {
            class: "toggle-style-attribute-button",
            onclick: move |_| include_background.toggle(),
            "Toggle style"
        }
    }
}

// Regression test for namespaced style ownership across renders
#[component]
fn StyleNamespaceOwnership() -> Element {
    let mut step = use_signal(|| 0u8);
    let style = if step() == 2 {
        "width: 10px"
    } else {
        "color: red"
    };
    let color = if step() >= 1 { Some("blue") } else { None };
    rsx! {
        div {
            id: "style-namespace-div",
            style: style,
            color: color,
        }
        button {
            class: "advance-style-namespace-button",
            onclick: move |_| step += 1,
            "Advance style namespace"
        }
    }
}

// Regression test for namespaced style shorthands surviving style attribute updates
#[component]
fn StyleNamespaceShorthand() -> Element {
    let mut step = use_signal(|| 0u8);
    let style = if step() == 2 {
        "width: 20px"
    } else {
        "color: red"
    };
    let background = if step() >= 1 {
        Some("rgb(0, 128, 0)")
    } else {
        None
    };
    rsx! {
        div {
            id: "style-shorthand-div",
            style: style,
            background: background,
        }
        button {
            class: "advance-style-shorthand-button",
            onclick: move |_| step += 1,
            "Advance style shorthand"
        }
    }
}

// Regression test for var() shorthand declarations when the style attribute updates
#[component]
fn StyleVarShorthand() -> Element {
    let mut use_var = use_signal(|| false);
    rsx! {
        div {
            id: "style-var-div",
            style: if use_var() {
                "background: var(--surface, rgb(0, 128, 0))"
            } else {
                "background: rgb(0, 0, 255)"
            },
        }
        button {
            class: "toggle-style-var-button",
            onclick: move |_| use_var.toggle(),
            "Toggle style var"
        }
    }
}

// Regression test for removing the style attribute while namespaced styles exist
#[component]
fn StyleAttributeRemoval() -> Element {
    let mut show_style = use_signal(|| true);
    rsx! {
        div {
            id: "style-remove-div",
            style: if show_style() { Some("width: 10px") } else { None },
            background_color: "rgb(0, 128, 0)",
        }
        button {
            class: "toggle-style-remove-button",
            onclick: move |_| show_style.toggle(),
            "Toggle style removal"
        }
    }
}

// Select elements have odd default behavior when you set the multiple attribute after mounting the element
// Regression test for https://github.com/DioxusLabs/dioxus/issues/3185
#[component]
fn SelectMultiple() -> Element {
    rsx! {
        select {
            id: "static-multiple-select",
            // This is static and will be set in the template
            multiple: "true",
            option { label: "Value1", value: "1" }
            option { label: "Value2", value: "2" }
        }

        select {
            id: "dynamic-multiple-select",
            // This is dynamic and will be set after it is mounted
            multiple: true,
            option { label: "Value1", value: "1" }
            option { label: "Value2", value: "2" }
        }
    }
}

fn main() {
    dioxus::logger::init(tracing::Level::TRACE).expect("failed to initialize logger");
    dioxus::launch(app);
}
