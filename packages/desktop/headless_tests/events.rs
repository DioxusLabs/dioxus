use dioxus::html::geometry::euclid::Vector3D;
use dioxus::prelude::*;
use dioxus_desktop::DesktopContext;

#[path = "./utils.rs"]
mod utils;

pub fn main() {
    #[cfg(not(windows))]
    utils::check_app_exits(app);
}

static RECEIVED_EVENTS: GlobalSignal<usize> = Signal::global(|| 0);

fn app() -> Element {
    let desktop_context: DesktopContext = consume_context();

    let received = RECEIVED_EVENTS();
    let expected = utils::EXPECTED_EVENTS();

    use_memo(move || {
        println!("expecting {} events", utils::EXPECTED_EVENTS());
        println!("received {} events", RECEIVED_EVENTS());
    });

    if expected != 0 && received == expected {
        println!("all events received");
        desktop_context.close();
    }

    rsx! {
        div {
            test_mounted {}
            test_button {}
            test_mouse_move_div {}
            test_mouse_click_div {}
            test_mouse_dblclick_div {}
            test_mouse_down_div {}
            test_mouse_up_div {}
            test_mouse_scroll_div {}
            test_scroll_does_not_bubble {}
            test_key_down_div {}
            test_key_up_div {}
            test_key_press_div {}
            test_global_keydown {}
            test_global_click_and_resize {}
            test_global_passive_wheel {}
            test_focus_in_div {}
            test_focus_out_div {}
            test_form_input {}
            test_input_serialization {}
            test_form_submit {}
            test_select_multiple_options {}
            test_unicode {}
            test_before_input {}
            test_before_input_composing {}
            test_before_input_contenteditable {}
            test_paste {}
        }
    }
}

fn test_global_keydown() -> Element {
    use_hook(|| utils::EXPECTED_EVENTS.with_mut(|x| *x += 1));
    let mut mounted = use_signal(|| false);
    use_window_listener!(
        keydown,
        move |event| {
            if event.key() == Key::Named(dioxus::html::NamedKey::Escape) {
                event.prevent_default();
            }
        },
        capture: true,
    );
    use_effect(move || {
        if mounted() {
            spawn(async move {
                let dispatched: bool = document::eval(
                    r#"
                        // Listeners are attached through the edit stream, which is not
                        // ordered relative to eval.
                        while (window.interpreter.globalEventListeners.size === 0) {
                            await new Promise((resolve) => setTimeout(resolve, 10));
                        }
                        return document.getElementById("global-keydown").dispatchEvent(
                            new KeyboardEvent("keydown", {
                                key: "Escape",
                                bubbles: true,
                                cancelable: true,
                            })
                        );
                    "#,
                )
                .join()
                .await
                .unwrap();
                assert!(
                    !dispatched,
                    "window listener did not cancel the keyboard event"
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            });
        }
    });
    rsx! {
        div { id: "global-keydown", onmounted: move |_| mounted.set(true) }
    }
}

fn test_global_click_and_resize() -> Element {
    use_hook(|| utils::EXPECTED_EVENTS.with_mut(|x| *x += 1));
    let mut mounted = use_signal(|| false);
    let mut viewport_events = use_signal(|| 0);
    let mut viewport_width = use_signal(|| 0.0);
    let file_events = use_signal(Vec::new);

    let record_selection = |mut events: Signal<Vec<&'static str>>, source, event: FormEvent| {
        if let Some(dioxus::html::FormValue::File(Some(file))) =
            event.get_first("global-click-file")
        {
            assert_eq!(file.name(), "selection.jpg");
            events.write().push(source);
        }
    };

    use_window_listener!(
        click,
        move |event| {
            if event.client_coordinates().x == 101.0 {
                event.prevent_default();
            }
        },
        capture: true,
    );
    use_document_listener!(click, move |event| {
        if event.client_coordinates().x == 102.0 {
            event.prevent_default();
        }
    });
    use_window_listener!(click, move |event| {
        if event.client_coordinates().x == 103.0 {
            event.prevent_default();
        }
    });
    use_window_listener!(
        resize,
        move |event| {
            viewport_events += 1;
            viewport_width.set(event.width());
        },
        capture: true,
    );
    use_document_listener!(
        input,
        move |event| record_selection(file_events, "document input", event),
        capture: true,
    );
    use_window_listener!(change, move |event| {
        record_selection(file_events, "window change", event);
    });
    use_effect(move || {
        if mounted() {
            spawn(async move {
                let (failures, window_width): (Vec<String>, f64) = document::eval(
                    r##"
                        const interpreter = window.interpreter;
                        const delay = () => new Promise(resolve => setTimeout(resolve, 10));
                        for (let i = 0; i < 200 && interpreter.globalEventListeners.size < 7; i++) await delay();
                        if (interpreter.globalEventListeners.size < 7) {
                            return [["global listeners did not register"], window.innerWidth];
                        }

                        const failures = [];
                        const calls = [];
                        let fileRequest;
                        const send = interpreter.sendIpcMessage;
                        const fetch = interpreter.fetchAgainstHost;
                        interpreter.sendIpcMessage = function(method, params) {
                            if (method === "browser_open" && params.href === "#global-click-link") {
                                calls.push(method);
                            } else {
                                return send.call(this, method, params);
                            }
                        };
                        interpreter.fetchAgainstHost = function(path, data) {
                            if (path === "__file_dialog" && data.target_name === "global-click-file") {
                                calls.push(path);
                                fileRequest = data;
                                const values = data.accept === ".jpg" ? [{
                                    key: data.target_name,
                                    file: { path: "/selection.jpg", size: 42, last_modified: 0, content_type: "image/jpeg" },
                                }] : [];
                                return Promise.resolve(new Response(JSON.stringify({ values })));
                            }
                            return fetch.call(this, path, data);
                        };
                        try {
                            for (const [id, action] of [
                                ["global-click-link", "browser_open"],
                                ["global-click-file", "__file_dialog"],
                            ]) {
                                const element = document.getElementById(id);
                                for (const [clientX, phase] of [
                                    [101, "window capture"],
                                    [102, "document bubble"],
                                    [103, "window bubble"],
                                    [104, "uncancelled"],
                                ]) {
                                    calls.length = 0;
                                    const result = element.dispatchEvent(new MouseEvent("click", {
                                        bubbles: true, cancelable: true, clientX,
                                    }));
                                    await delay();
                                    const expectedAction = phase === "uncancelled" ? action : "";
                                    if (result !== false || calls.join(",") !== expectedAction) {
                                        failures.push(`${action} ${phase}: dispatch returned ${result}, calls: ${calls}`);
                                    }
                                }
                            }

                            const file = document.getElementById("global-click-file");
                            const clickFile = () => file.dispatchEvent(new MouseEvent("click", {
                                bubbles: true, cancelable: true,
                            }));
                            file.accept = ".jpg";
                            file.multiple = true;
                            file.setAttribute("webkitdirectory", "true");
                            window.addEventListener("click", () => {
                                file.accept = ".txt";
                                file.multiple = false;
                                file.removeAttribute("webkitdirectory");
                            }, { once: true });
                            calls.length = 0;
                            clickFile();
                            await delay();
                            if (calls.join(",") !== "__file_dialog" || fileRequest?.accept !== ".jpg"
                                || !fileRequest.multiple || !fileRequest.directory) {
                                failures.push("file dialog did not use click-time settings");
                            }

                            window.addEventListener("click", () => file.remove(), { once: true });
                            calls.length = 0;
                            clickFile();
                            await delay();
                            if (calls.length) failures.push("file dialog opened for a detached input");
                        } finally {
                            interpreter.sendIpcMessage = send;
                            interpreter.fetchAgainstHost = fetch;
                        }

                        const form = document.createElement("form");
                        form.innerHTML = '<input name="required" required><button type="button">Click</button>';
                        let invalid = 0;
                        let formData = 0;
                        form.addEventListener("invalid", () => invalid++, true);
                        form.addEventListener("formdata", () => formData++);
                        // Leave the delegated element-event path out of this click.
                        document.body.append(form);
                        form.querySelector("button").click();
                        form.remove();
                        if (invalid || formData) failures.push(`global click serialized form data (${invalid}, ${formData})`);

                        document.getElementById("global-click-link").dispatchEvent(new CustomEvent("resize"));
                        window.dispatchEvent(new Event("resize"));
                        return [failures, window.innerWidth];
                    "##,
                )
                .join()
                .await
                .unwrap();
                assert!(failures.is_empty(), "{}", failures.join("\n"));
                assert_eq!(*viewport_events.peek(), 1, "only window resize should fire");
                assert_eq!(*viewport_width.peek(), window_width);
                assert_eq!(
                    &*file_events.peek(),
                    &[
                        "document input",
                        "element input",
                        "element change",
                        "window change"
                    ]
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            });
        }
    });

    rsx! {
        a {
            id: "global-click-link",
            href: "#global-click-link",
            onclick: |_| {},
            onmounted: move |_| mounted.set(true),
            "Link"
        }
        input {
            id: "global-click-file",
            r#type: "file",
            name: "global-click-file",
            oninput: move |event| record_selection(file_events, "element input", event),
            onchange: move |event| record_selection(file_events, "element change", event),
        }
    }
}

// Passive listeners cannot cancel the event, so the webview must not block on them, and one
// message carries the event to all of them.
fn test_global_passive_wheel() -> Element {
    const EVENTS: usize = 5;
    use_hook(|| utils::EXPECTED_EVENTS.with_mut(|x| *x += 1));
    let mut mounted = use_signal(|| false);
    let mut first = use_signal(|| 0);
    let mut second = use_signal(|| 0);
    let mut done = use_signal(|| false);
    use_window_listener!(wheel, move |_| first += 1, passive: true);
    use_window_listener!(wheel, move |_| second += 1, passive: true);
    use_effect(move || {
        if mounted() {
            spawn(async move {
                let (sync_requests, posted): (usize, usize) = document::eval(&format!(
                    r#"
                        while ((window.interpreter.globalEventGroups.get("5:wheel")?.ids.size ?? 0) < 2) {{
                            await new Promise((resolve) => setTimeout(resolve, 10));
                        }}
                        let syncRequests = 0;
                        let posted = 0;
                        const open = XMLHttpRequest.prototype.open;
                        XMLHttpRequest.prototype.open = function (...args) {{
                            syncRequests += 1;
                            return open.apply(this, args);
                        }};
                        const ipc = window.interpreter.ipc;
                        window.interpreter.ipc = {{
                            postMessage(message) {{
                                if (JSON.parse(message).method === "global_event") posted += 1;
                                ipc.postMessage(message);
                            }},
                        }};
                        for (let i = 0; i < {EVENTS}; i++) {{
                            window.dispatchEvent(new WheelEvent("wheel", {{ deltaY: 1 }}));
                        }}
                        XMLHttpRequest.prototype.open = open;
                        window.interpreter.ipc = ipc;
                        return [syncRequests, posted];
                    "#
                ))
                .join()
                .await
                .unwrap();
                assert_eq!(sync_requests, 0, "passive listeners blocked the webview");
                assert_eq!(posted, EVENTS, "passive listeners did not share a message");
            });
        }
    });
    use_effect(move || {
        if first() == EVENTS && second() == EVENTS && !done() {
            done.set(true);
            RECEIVED_EVENTS.with_mut(|x| *x += 1);
        }
    });
    rsx! {
        div { onmounted: move |_| mounted.set(true) }
    }
}

fn test_mounted() -> Element {
    use_hook(|| utils::EXPECTED_EVENTS.with_mut(|x| *x += 1));
    let mut onmounted_triggered = use_signal(|| false);

    rsx! {
        div {
            width: "100px",
            height: "100px",
            onmounted: move |evt| async move {
                let rect = evt.get_client_rect().await.unwrap();
                println!("rect: {rect:?}");
                assert_eq!(rect.width(), 100.0);
                assert_eq!(rect.height(), 100.0);
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
                // Onmounted should only be called once
                let mut onmounted_triggered_write = onmounted_triggered.write();
                assert!(!*onmounted_triggered_write);
                *onmounted_triggered_write = true;
            }
        }
    }
}

fn test_button() -> Element {
    utils::mock_event(
        "button",
        r#"new MouseEvent("click", {
            view: window,
            bubbles: true,
            cancelable: true,
            button: 0,
        })"#,
    );

    rsx! {
        button {
            id: "button",
            onclick: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert!(event.data.held_buttons().is_empty());
                assert_eq!(
                    event.data.trigger_button(),
                    Some(dioxus_html::input_data::MouseButton::Primary),
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_mouse_move_div() -> Element {
    utils::mock_event(
        "mouse_move_div",
        r#"new MouseEvent("mousemove", {
        view: window,
        bubbles: true,
        cancelable: true,
        buttons: 2,
        })"#,
    );

    rsx! {
        div {
            id: "mouse_move_div",
            onmousemove: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert!(
                    event
                        .data
                        .held_buttons()
                        .contains(dioxus_html::input_data::MouseButton::Secondary),
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_mouse_click_div() -> Element {
    utils::mock_event(
        "mouse_click_div",
        r#"new MouseEvent("click", {
        view: window,
        bubbles: true,
        cancelable: true,
        buttons: 2,
        button: 2,
        })"#,
    );

    rsx! {
        div {
            id: "mouse_click_div",
            onclick: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert!(
                    event
                        .data
                        .held_buttons()
                        .contains(dioxus_html::input_data::MouseButton::Secondary),
                );
                assert_eq!(
                    event.data.trigger_button(),
                    Some(dioxus_html::input_data::MouseButton::Secondary),
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_mouse_dblclick_div() -> Element {
    utils::mock_event(
        "mouse_dblclick_div",
        r#"new MouseEvent("dblclick", {
            view: window,
            bubbles: true,
            cancelable: true,
            buttons: 1|2,
            button: 2,
        })"#,
    );

    rsx! {
        div {
            id: "mouse_dblclick_div",
            ondoubleclick: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert!(
                    event
                        .data
                        .held_buttons()
                        .contains(dioxus_html::input_data::MouseButton::Primary),
                );
                assert!(
                    event
                        .data
                        .held_buttons()
                        .contains(dioxus_html::input_data::MouseButton::Secondary),
                );
                assert_eq!(
                    event.data.trigger_button(),
                    Some(dioxus_html::input_data::MouseButton::Secondary),
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_mouse_down_div() -> Element {
    utils::mock_event(
        "mouse_down_div",
        r#"new MouseEvent("mousedown", {
            view: window,
            bubbles: true,
            cancelable: true,
            buttons: 2,
            button: 2,
        })"#,
    );

    rsx! {
        div {
            id: "mouse_down_div",
            onmousedown: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert!(
                    event
                        .data
                        .held_buttons()
                        .contains(dioxus_html::input_data::MouseButton::Secondary),
                );
                assert_eq!(
                    event.data.trigger_button(),
                    Some(dioxus_html::input_data::MouseButton::Secondary),
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_mouse_up_div() -> Element {
    utils::mock_event(
        "mouse_up_div",
        r#"new MouseEvent("mouseup", {
            view: window,
            bubbles: true,
            cancelable: true,
            buttons: 0,
            button: 0,
        })"#,
    );

    rsx! {
        div {
            id: "mouse_up_div",
            onmouseup: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert!(event.data.held_buttons().is_empty());
                assert_eq!(
                    event.data.trigger_button(),
                    Some(dioxus_html::input_data::MouseButton::Primary),
                );
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_mouse_scroll_div() -> Element {
    utils::mock_event(
        "wheel_div",
        r#"new WheelEvent("wheel", {
            view: window,
            deltaX: 1.0,
            deltaY: 2.0,
            deltaZ: 3.0,
            deltaMode: 0x00,
            bubbles: true,
        })"#,
    );

    rsx! {
        div {
            id: "wheel_div",
            width: "100px",
            height: "100px",
            background_color: "red",
            onwheel: move |event| {
                println!("{:?}", event.data);
                let dioxus_html::geometry::WheelDelta::Pixels(delta) = event.data.delta() else {
                    panic!("Expected delta to be in pixels")
                };
                assert_eq!(delta, Vector3D::new(1.0, 2.0, 3.0));
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_scroll_does_not_bubble() -> Element {
    utils::mock_event("scroll_child", r#"new Event("scroll", { bubbles: false })"#);

    rsx! {
        div {
            id: "scroll_parent",
            onscroll: move |_| -> () {
                panic!("non-bubbling scroll event reached ancestor");
            },
            div {
                id: "scroll_child",
                width: "100px",
                height: "20px",
                overflow_y: "auto",
                onscroll: move |event| {
                    println!("{:?}", event.data);
                    RECEIVED_EVENTS.with_mut(|x| *x += 1);
                },
                div {
                    height: "100px",
                    "Scrollable content"
                }
            }
        }
    }
}

fn test_key_down_div() -> Element {
    utils::mock_event(
        "key_down_div",
        r#"new KeyboardEvent("keydown", {
        key: "a",
        code: "KeyA",
        location: 0,
        repeat: true,
        keyCode: 65,
        charCode: 97,
        char: "a",
        charCode: 0,
        altKey: false,
        ctrlKey: false,
        metaKey: false,
        shiftKey: false,
        isComposing: true,
        which: 65,
        bubbles: true,
        })"#,
    );
    rsx! {
        input {
            id: "key_down_div",
            onkeydown: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert_eq!(event.data.key().to_string(), "a");
                assert_eq!(event.data.code().to_string(), "KeyA");
                assert_eq!(event.data.location(), Location::Standard);
                assert!(event.data.is_auto_repeating());
                assert!(event.data.is_composing());
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}
fn test_key_up_div() -> Element {
    utils::mock_event(
        "key_up_div",
        r#"new KeyboardEvent("keyup", {
        key: "a",
        code: "KeyA",
        location: 0,
        repeat: false,
        keyCode: 65,
        charCode: 97,
        char: "a",
        charCode: 0,
        altKey: false,
        ctrlKey: false,
        metaKey: false,
        shiftKey: false,
        isComposing: false,
        which: 65,
        bubbles: true,
        })"#,
    );

    rsx! {
        input {
            id: "key_up_div",
            onkeyup: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert_eq!(event.data.key().to_string(), "a");
                assert_eq!(event.data.code().to_string(), "KeyA");
                assert_eq!(event.data.location(), Location::Standard);
                assert!(!event.data.is_auto_repeating());
                assert!(!event.data.is_composing());
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}
fn test_key_press_div() -> Element {
    utils::mock_event(
        "key_press_div",
        r#"new KeyboardEvent("keypress", {
        key: "a",
        code: "KeyA",
        location: 0,
        repeat: false,
        keyCode: 65,
        charCode: 97,
        char: "a",
        charCode: 0,
        altKey: false,
        ctrlKey: false,
        metaKey: false,
        shiftKey: false,
        isComposing: false,
        which: 65,
        bubbles: true,
        })"#,
    );
    rsx! {
        input {
            id: "key_press_div",
            onkeypress: move |event| {
                println!("{:?}", event.data);
                assert!(event.data.modifiers().is_empty());
                assert_eq!(event.data.key().to_string(), "a");
                assert_eq!(event.data.code().to_string(), "KeyA");
                assert_eq!(event.data.location(), Location::Standard);
                assert!(!event.data.is_auto_repeating());
                assert!(!event.data.is_composing());
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_focus_in_div() -> Element {
    utils::mock_event(
        "focus_in_div",
        r#"new FocusEvent("focusin", {bubbles: true})"#,
    );

    rsx! {
        input {
            id: "focus_in_div",
            onfocusin: move |event| {
                println!("{:?}", event.data);
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_focus_out_div() -> Element {
    utils::mock_event(
        "focus_out_div",
        r#"new FocusEvent("focusout",{bubbles: true})"#,
    );
    rsx! {
        input {
            id: "focus_out_div",
            onfocusout: move |event| {
                println!("{:?}", event.data);
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_form_input() -> Element {
    let mut values = use_signal(Vec::new);

    utils::mock_event_with_extra(
        "form-username",
        r#"new Event("input", { bubbles: true, cancelable: true, composed: true })"#,
        r#"element.value = "hello";"#,
    );

    let set_username = move |ev: FormEvent| {
        values.set(ev.values());

        // The value of the input should match
        assert_eq!(ev.value(), "hello");

        // And then the value the form gives us should also match
        values.with_mut(|x| {
            assert_eq!(x.iter().find(|f| f.0 == "username").unwrap().1, "hello");
            assert_eq!(x.iter().find(|f| f.0 == "full-name").unwrap().1, "lorem");
            assert_eq!(x.iter().find(|f| f.0 == "password").unwrap().1, "ipsum");
            assert_eq!(x.iter().find(|f| f.0 == "color").unwrap().1, "red");
        });
        RECEIVED_EVENTS.with_mut(|x| *x += 1);
    };

    rsx! {
        div {
            h1 { "Form" }
            form {
                id: "form",
                oninput: move |ev| {
                    values.set(ev.values());
                },
                onsubmit: move |ev| {
                    println!("{ev:?}");
                },
                input {
                    r#type: "text",
                    name: "username",
                    id: "form-username",
                    oninput: set_username
                }
                input { r#type: "text", name: "full-name", value: "lorem" }
                input { r#type: "password", name: "password", value: "ipsum" }
                input {
                    r#type: "radio",
                    name: "color",
                    value: "red",
                    checked: true
                }
                input { r#type: "radio", name: "color", value: "blue" }
                button { r#type: "submit", value: "Submit", "Submit the form" }
            }
        }
    }
}

fn test_input_serialization() -> Element {
    use_hook(|| utils::EXPECTED_EVENTS.with_mut(|x| *x += 1));
    let mut values = use_signal(Vec::new);

    rsx! {
        form {
            id: "input-serialization",
            oninput: move |event| values.write().push(event.value()),
            onmounted: move |_| async move {
                let (invalid, formdata, validity): (usize, [usize; 2], [bool; 2]) = document::eval(
                    r#"
                    const form = document.getElementById("input-serialization");
                    const [text, checkbox] = form.elements;
                    let invalid = 0;
                    let formdata = 0;
                    form.addEventListener("invalid", () => invalid++, true);
                    form.addEventListener("formdata", () => formdata++);

                    // Inspect the serialized form validity before conversion to FormData in Rust.
                    const interpreter = window.interpreter;
                    const send = interpreter.sendSerializedEvent;
                    const validity = [];
                    interpreter.sendSerializedEvent = function (body) {
                        if (body.name === "input") validity.push(body.data.valid);
                        return send.call(this, body);
                    };
                    try {
                        text.value = "a";
                        text.dispatchEvent(new InputEvent("input", { bubbles: true, data: "a" }));
                        const first = formdata;
                        checkbox.checked = true;
                        checkbox.dispatchEvent(new Event("input", { bubbles: true }));
                        return [invalid, [first, formdata - first], validity];
                    } finally {
                        interpreter.sendSerializedEvent = send;
                    }
                    "#,
                )
                .join()
                .await
                .unwrap();
                assert_eq!(invalid, 0);
                // Constructing FormData still fires a spurious formdata event. Allow zero
                // if we remove that side effect, but catch duplicate serialization today.
                assert!(formdata.iter().all(|&count| count <= 1), "{formdata:?}");
                assert_eq!(validity, [false, true]);
                assert_eq!(&*values.peek(), &["a", "true"]);
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            },
            // A named control can shadow the form's matches method.
            input { name: "matches" }
            input { r#type: "checkbox", name: "agree", required: true }
        }
    }
}

fn test_form_submit() -> Element {
    let mut values = use_signal(Vec::new);

    utils::mock_event_with_extra(
        "form-submitter",
        r#"new Event("submit", { bubbles: true, cancelable: true, composed: true })"#,
        r#"element.submit();"#,
    );
    utils::mock_event(
        "form-submitter",
        r#"new Event("reset", { bubbles: true, cancelable: true })"#,
    );

    let set_values = move |ev: FormEvent| {
        assert_eq!(ev.get_first("closest").unwrap(), "shadowed");
        values.set(ev.values());
        values.with_mut(|x| {
            assert_eq!(x.iter().find(|f| f.0 == "username").unwrap().1, "goodbye");
            assert_eq!(x.iter().find(|f| f.0 == "full-name").unwrap().1, "lorem");
            assert_eq!(x.iter().find(|f| f.0 == "password").unwrap().1, "ipsum");
            assert_eq!(x.iter().find(|f| f.0 == "color").unwrap().1, "red");
        });
        RECEIVED_EVENTS.with_mut(|x| *x += 1);
    };

    rsx! {
        div {
            h1 { "Form" }
            form { id: "form-submitter", onsubmit: set_values, onreset: set_values,
                input { r#type: "hidden", name: "closest", value: "shadowed" }
                input {
                    r#type: "text",
                    name: "username",
                    id: "username",
                    value: "goodbye"
                }
                input { r#type: "text", name: "full-name", value: "lorem" }
                input { r#type: "password", name: "password", value: "ipsum" }
                input {
                    r#type: "radio",
                    name: "color",
                    value: "red",
                    checked: true
                }
                input { r#type: "radio", name: "color", value: "blue" }
                button { r#type: "submit", value: "Submit", "Submit the form" }
            }
        }
    }
}

fn test_select_multiple_options() -> Element {
    utils::mock_event_with_extra(
        "select-many",
        r#"new Event("input", { bubbles: true, cancelable: true, composed: true })"#,
        r#"
            document.getElementById('usa').selected = true;
            document.getElementById('canada').selected = true;
            document.getElementById('mexico').selected = false;
        "#,
    );

    rsx! {
        select {
            id: "select-many",
            name: "country",
            multiple: true,
            oninput: move |ev| {
                let values = ev.value();
                let values = values.split(',').collect::<Vec<_>>();
                assert_eq!(values, vec!["usa", "canada"]);
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            },
            option { id: "usa", value: "usa", "USA" }
            option { id: "canada", value: "canada", "Canada" }
            option { id: "mexico", value: "mexico", selected: true, "Mexico" }
        }
    }
}

fn test_unicode() -> Element {
    // emulate an oninput event with a unicode character
    utils::mock_event_with_extra(
        "unicode",
        r#"new InputEvent("input", {
            inputType: 'insertText',
            bubbles: true,
            cancelable: true,
        })"#,
        r#"
            element.value = "🦀";
        "#,
    );

    rsx! {
        input {
            id: "unicode",
            oninput: move |event| {
                println!("{:?}", event.data);
                assert_eq!(event.data.value(), "🦀");
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_before_input() -> Element {
    // Set the element's value *before* dispatching so the handler observes the
    // pre-change value (semantically what `beforeinput` exposes).
    utils::mock_event_with_extra(
        "before_input",
        r#"new InputEvent("beforeinput", {
            inputType: 'insertText',
            data: 'x',
            bubbles: true,
            cancelable: true,
            isComposing: false,
        })"#,
        r#"
            element.value = "hello";
        "#,
    );

    rsx! {
        input {
            id: "before_input",
            onbeforeinput: move |event| {
                println!("{:?}", event.data);
                assert_eq!(event.data.input_type(), InputType::InsertText);
                assert_eq!(event.data.data().as_deref(), Some("x"));
                assert!(!event.data.is_composing());
                assert_eq!(event.data.value(), "hello");
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_before_input_composing() -> Element {
    utils::mock_event(
        "before_input_composing",
        r#"new InputEvent("beforeinput", {
            inputType: 'insertCompositionText',
            data: 'あ',
            bubbles: true,
            cancelable: true,
            isComposing: true,
        })"#,
    );

    rsx! {
        input {
            id: "before_input_composing",
            onbeforeinput: move |event| {
                assert_eq!(event.data.input_type(), InputType::InsertCompositionText);
                assert_eq!(event.data.data().as_deref(), Some("あ"));
                assert!(event.data.is_composing());
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_before_input_contenteditable() -> Element {
    // Contenteditable elements have no `value` property; the JS serializer should
    // fall back to `textContent` so desktop matches the wasm renderer.
    utils::mock_event_with_extra(
        "before_input_contenteditable",
        r#"new InputEvent("beforeinput", {
            inputType: 'insertText',
            data: 'z',
            bubbles: true,
            cancelable: true,
            isComposing: false,
        })"#,
        r#"
            element.textContent = "draft";
        "#,
    );

    rsx! {
        div {
            id: "before_input_contenteditable",
            contenteditable: "true",
            onbeforeinput: move |event| {
                assert_eq!(event.data.input_type(), InputType::InsertText);
                assert_eq!(event.data.data().as_deref(), Some("z"));
                assert_eq!(event.data.value(), "draft");
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}

fn test_paste() -> Element {
    utils::mock_event(
        "paste",
        r#"(() => {
            let data = new DataTransfer();
            data.setData("text/plain", "pasted text");
            return new ClipboardEvent("paste", {
                clipboardData: data,
                bubbles: true,
                cancelable: true,
            });
        })()"#,
    );

    rsx! {
        input {
            id: "paste",
            onpaste: move |event| {
                let pasted = event.data.data_transfer().get_as_text();
                println!("pasted: {pasted:?}");
                assert_eq!(pasted.as_deref(), Some("pasted text"));
                RECEIVED_EVENTS.with_mut(|x| *x += 1);
            }
        }
    }
}
