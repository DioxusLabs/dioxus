use html_parser::Dom;

// Regression test for https://github.com/DioxusLabs/dioxus/issues/3037
// We need to escape html entities as we translate html because rsx doesn't support them
#[test]
fn escaped_text() {
    let html = r#"<div>&lt;div&gt;&#x231b;&#x231b;&#x231b;&#x231b;</div>"#.trim();

    let dom = Dom::parse(html).unwrap();

    let body = dioxus_rsx_rosetta::rsx_from_html(&dom);

    let out = dioxus_autofmt::write_block_out(&body).unwrap();

    let expected = r#"
    div { "<div>⌛⌛⌛⌛" }"#;
    pretty_assertions::assert_eq!(&out, &expected);
}

#[test]
fn escaped_attributes() {
    let html = r#"<a href="/search?a=1&amp;b=2"
        id="a&amp;b"
        class="a&amp;b active"
        data-once="&amp;amp;"
        title="&quot;Hi&quot; &#123;name&#125; C:\path"
        data-literal='"Hi" {{name}} C:\path'>A &amp; B</a>"#;

    let dom = Dom::parse(html).unwrap();
    let body = dioxus_rsx_rosetta::rsx_from_html(&dom);
    let out = dioxus_autofmt::write_block_out(&body).unwrap();

    let expected = r#"
    a {
        class: "a&b active",
        "data-literal": "\"Hi\" {{name}} C:\\path",
        "data-once": "&amp;",
        href: "/search?a=1&b=2",
        id: "a&b",
        title: "\"Hi\" {{name}} C:\\path",
        "A & B"
    }"#;
    pretty_assertions::assert_eq!(&out, &expected);
}

#[test]
fn attribute_character_references_follow_html_rules() {
    let html =
        r#"<a href="/under&UnderBar;bar?x=1&copy=2" title="&#128; {{raw}} &#0; &fjlig;">link</a>"#;

    let dom = Dom::parse(html).unwrap();
    let body = dioxus_rsx_rosetta::rsx_from_html(&dom);
    let out = dioxus_autofmt::write_block_out(&body).unwrap();

    let expected = r#"
    a { href: "/under_bar?x=1&copy=2", title: "€ {{raw}} � fj", "link" }"#;
    pretty_assertions::assert_eq!(&out, &expected);
}
