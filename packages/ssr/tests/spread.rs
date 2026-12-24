use dioxus_core::prelude::*;

#[test]
fn last_spread_value_wins_on_each_element() {
    let class = "named";
    let first = vec![Attribute::new("class", "first", None, false)];
    let last = vec![
        Attribute::new("class", "second", None, false),
        Attribute::new("class", "third & last", None, false),
    ];
    let remove = vec![
        Attribute::new("class", None::<&str>, None, false),
        Attribute::new("disabled", false, None, false),
    ];
    let html = dioxus_ssr::render_element(rsx! {
        div {
            class,
            ..first,
            ..last,
            input { class: "base", disabled: "true", ..remove }
        }
    });

    assert_eq!(html, r#"<div class="third &#38; last"><input/></div>"#);
}

#[test]
fn removing_the_last_attribute_preserves_the_input_value() {
    let value = 7;
    let class = "default";
    let remove = vec![Attribute::new("class", None::<&str>, None, false)];
    let html = dioxus_ssr::render_element(rsx! {
        input { value, class, ..remove }
    });

    // An unquoted value would include the slash in `/>`.
    assert_eq!(html, r#"<input value="7"/>"#);
}

#[test]
fn styles_and_listeners_do_not_shadow_html_attributes() {
    let dom = VirtualDom::prebuilt(|| {
        let styles = vec![Attribute::new("width", "20px", Some("style"), false)];
        rsx! {
            img { "width": "42", "onclick": "return false", onclick: |_| {}, ..styles }
        }
    });

    assert_eq!(
        dioxus_ssr::render(&dom),
        r#"<img width="42" onclick="return false" style="width:20px;"/>"#
    );
}

#[test]
fn spread() {
    let dom = VirtualDom::prebuilt(app);
    let html = dioxus_ssr::render(&dom);

    // The dynamic-attribute slot is normalized by (name, namespace), so spread
    // attributes and style declarations are emitted in sorted order.
    assert_eq!(
        html,
        r#"<audio data-custom-attribute="value" style="height:10px;left:1;width:10px;">1: hello1
2: hello2</audio>"#
    );
}

fn app() -> Element {
    rsx! {
        SpreadableComponent {
            width: "10px",
            extra_data: "hello{1}",
            extra_data2: "hello{2}",
            height: "10px",
            left: 1,
            "data-custom-attribute": "value",
        }
    }
}

#[derive(Props, PartialEq, Clone)]
struct Props {
    #[props(extends = GlobalAttributes)]
    attributes: Vec<Attribute>,

    extra_data: String,

    extra_data2: String,
}

#[component]
fn SpreadableComponent(props: Props) -> Element {
    rsx! {
        audio { ..props.attributes, "1: {props.extra_data}\n2: {props.extra_data2}" }
    }
}
