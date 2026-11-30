use html_parser::Dom;

#[test]
fn simple_elements() {
    let html = r#"
    <div>
        <div class="asd">hello world!</div>
        <div id="asd">hello world!</div>
        <div id="asd">hello world!</div>
        <div for="asd">hello world!</div>
        <div async="asd">hello world!</div>
    </div>
    "#
    .trim();

    let dom = Dom::parse(html).unwrap();

    let body = dioxus_rsx_rosetta::rsx_from_html(&dom);

    let out = dioxus_autofmt::write_block_out(&body).unwrap();

    let expected = r#"
    div {
        div { class: "asd", "hello world!" }
        div { id: "asd", "hello world!" }
        div { id: "asd", "hello world!" }
        div { r#for: "asd", "hello world!" }
        div { r#async: true, "hello world!" }
    }"#;
    pretty_assertions::assert_eq!(&out, &expected);
}

#[test]
fn present_boolean_attributes() {
    let html = r#"
    <div>
        <input type="checkbox" checked disabled required>
        <input disabled="" readonly="readonly" aria-hidden="true" value="">
        <input disabled="disabled" aria-checked="false" draggable="false">
        <input DISABLED="Disabled">
        <input DISABLED="false">
        <input type="checkbox" checked="false" disabled="false">
        <div hidden="until-found"></div>
        <div HIDDEN="Until-Found"></div>
        <my-widget default="monthly"></my-widget>
        <my-widget hidden></my-widget>
    </div>
    "#
    .trim();

    let dom = Dom::parse(html).unwrap();

    let body = dioxus_rsx_rosetta::rsx_from_html(&dom);

    let out = dioxus_autofmt::write_block_out(&body).unwrap();

    let expected = r#"
    div {
        input {
            checked: true,
            disabled: true,
            r#type: "checkbox",
            required: true,
        }
        input {
            aria_hidden: "true",
            disabled: true,
            readonly: true,
            value: "",
        }
        input { aria_checked: "false", disabled: true, draggable: "false" }
        input { disabled: true }
        input { disabled: true }
        input { checked: true, disabled: true, r#type: "checkbox" }
        div { hidden: "until-found" }
        div { "HIDDEN": "Until-Found" }
        my-widget { default: "monthly" }
        my-widget { hidden: true }
    }"#;
    pretty_assertions::assert_eq!(&out, &expected);
}

#[test]
fn deeply_nested() {
    let html = r#"
    <div>
        <div class="asd">
            <div class="asd">
                <div class="asd">
                    <div class="asd">
                    </div>
                </div>
            </div>
        </div>
    </div>
    "#
    .trim();

    let dom = Dom::parse(html).unwrap();

    let body = dioxus_rsx_rosetta::rsx_from_html(&dom);

    let out = dioxus_autofmt::write_block_out(&body).unwrap();

    let expected = r#"
    div {
        div { class: "asd",
            div { class: "asd",
                div { class: "asd",
                    div { class: "asd" }
                }
            }
        }
    }"#;
    pretty_assertions::assert_eq!(&out, &expected);
}
