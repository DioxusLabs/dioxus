use dioxus_rsx::CallBody;
use syn::parse_quote;

macro_rules! test_case {
    (
        $path:literal
    ) => {
        works(include!($path), include_str!($path))
    };
}

/// Ensure we can write RSX blocks without a source file
///
/// Useful in code generation use cases where we still want formatted code.
#[test]
fn write_block_out() {
    test_case!("./srcless/basic_expr.rsx");
    test_case!("./srcless/asset.rsx");
}

fn works(parsed: CallBody, src: &str) {
    let block = dioxus_autofmt::write_block_out(&parsed).unwrap();
    let src = src
        .trim()
        .trim_start_matches("parse_quote! {")
        .trim_end_matches('}');

    // normalize line endings for windows tests to pass
    pretty_assertions::assert_eq!(
        block.trim().lines().collect::<Vec<_>>().join("\n"),
        src.trim().lines().collect::<Vec<_>>().join("\n")
    );
}

fn format_text(input: dioxus_rsx::IfmtInput) -> String {
    let mut call: CallBody = parse_quote! { "placeholder" };
    let dioxus_rsx::BodyNode::Text(text) = &mut call.body_mut().roots[0] else {
        unreachable!()
    };
    text.input = input.into();
    dioxus_autofmt::write_block_out(&call)
        .unwrap()
        .trim()
        .to_string()
}

#[test]
fn edited_text_segments() {
    use dioxus_rsx::{IfmtInput, Segment};

    let mut input: IfmtInput = parse_quote! { "hello" };
    input.segments.push(Segment::Literal(" world".into()));
    assert_eq!(format_text(input.clone()), r#""hello world""#);

    input.segments.clear();
    assert_eq!(format_text(input), r#""""#);
}

#[test]
fn edited_interpolation_round_trip() {
    use dioxus_rsx::{IfmtInput, Segment};

    let mut input: IfmtInput = parse_quote! { r#"total {price:.2} {count + 1} {module::item()}"# };
    input.segments[0] = Segment::Literal("quoted \"{value}\"\n".into());
    let written = format_text(input.clone());
    let parsed: IfmtInput = syn::parse_str(&written).unwrap();
    assert_eq!(parsed.segments, input.segments);
    assert_eq!(format_text(parsed), written);
}

#[test]
fn preserve_unedited_raw_text() {
    let input = parse_quote! { r#"hello {name}"# };
    assert_eq!(format_text(input), r##"r#"hello {name}"#"##);
}

#[test]
fn source_only_constructors_keep_text() {
    use dioxus_rsx::{HotLiteral, TextNode};

    let text = TextNode::from_text("html text");
    assert_eq!(text.input.to_string_with_quotes(), r#""html text""#);
    assert_eq!(HotLiteral::from_raw_text("class").to_string(), r#""class""#);
}
