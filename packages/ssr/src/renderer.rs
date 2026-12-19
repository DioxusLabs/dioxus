use super::cache::Segment;
use crate::cache::StringCache;

use dioxus_vdom::{
    Attribute, AttributeValue, DynamicNode, DynamicNodeSlot, Element, MountedVNode, ScopeId,
    Template, VNodeChild, VirtualDom,
};
use rustc_hash::FxHashMap;
use std::fmt::Write;
use std::sync::Arc;

type ComponentRenderCallback = Arc<
    dyn Fn(&mut Renderer, &mut dyn Write, &VirtualDom, ScopeId) -> std::fmt::Result + Send + Sync,
>;

/// A virtualdom renderer that caches the templates it has seen for faster rendering
#[derive(Default)]
pub struct Renderer {
    /// A callback used to render components. You can set this callback to control what components are rendered and add wrappers around components that are not present in CSR
    render_components: Option<ComponentRenderCallback>,

    /// A cache of templates that have been rendered
    template_cache: FxHashMap<Template, Arc<StringCache>>,
}

impl Renderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the callback that the renderer uses to render components
    pub fn set_render_components(
        &mut self,
        callback: impl Fn(&mut Renderer, &mut dyn Write, &VirtualDom, ScopeId) -> std::fmt::Result
        + Send
        + Sync
        + 'static,
    ) {
        self.render_components = Some(Arc::new(callback));
    }

    /// Completely clear the renderer cache.
    pub fn clear(&mut self) {
        self.template_cache.clear();
        self.render_components = None;
    }

    /// Reset the callback that the renderer uses to render components
    pub fn reset_render_components(&mut self) {
        self.render_components = None;
    }

    pub fn render(&mut self, dom: &VirtualDom) -> String {
        let mut buf = String::new();
        self.render_to(&mut buf, dom).unwrap();
        buf
    }

    pub fn render_to<W: Write + ?Sized>(
        &mut self,
        buf: &mut W,
        dom: &VirtualDom,
    ) -> std::fmt::Result {
        self.render_scope(buf, dom, ScopeId::ROOT)
    }

    /// Render an element to a string
    pub fn render_element(&mut self, element: Element) -> String {
        let mut buf = String::new();
        self.render_element_to(&mut buf, element).unwrap();
        buf
    }

    /// Render an element to the buffer
    pub fn render_element_to<W: Write + ?Sized>(
        &mut self,
        buf: &mut W,
        element: Element,
    ) -> std::fmt::Result {
        fn lazy_app(props: Element) -> Element {
            props
        }
        let mut dom = VirtualDom::new_with_props(lazy_app, element);
        dom.rebuild_in_place();
        self.render_to(buf, &dom)
    }

    pub fn render_scope<W: Write + ?Sized>(
        &mut self,
        buf: &mut W,
        dom: &VirtualDom,
        scope: ScopeId,
    ) -> std::fmt::Result {
        let node = dom
            .get_scope(scope)
            .unwrap()
            .try_mounted_root_node()
            .unwrap();
        self.render_template(buf, dom, node, true)?;

        Ok(())
    }

    fn render_template<W: Write + ?Sized>(
        &mut self,
        mut buf: &mut W,
        dom: &VirtualDom,
        template: MountedVNode<'_>,
        parent_escaped: bool,
    ) -> std::fmt::Result {
        let entry = self
            .template_cache
            .entry(*template.vnode().template())
            .or_insert_with(move || Arc::new(StringCache::from_template(template.vnode()).unwrap()))
            .clone();

        let mut inner_html = None;

        // We need to keep track of the dynamic styles so we can insert them into the right place
        let mut accumulated_dynamic_styles = Vec::new();
        let mut dynamic_nodes = template
            .vnode()
            .dynamic_anchors()
            .flat_map(|anchor| anchor.nodes());
        let mut dynamic_node_idx = 0usize;
        let mut dynamic_attrs = template
            .vnode()
            .dynamic_anchors()
            .flat_map(|anchor| anchor.attrs());

        for (segment_idx, segment) in entry.segments.iter().enumerate() {
            match segment {
                Segment::Attr => {
                    let attrs = dynamic_attrs
                        .next()
                        .expect("SSR attr segment must point at dynamic attributes")
                        .attrs();
                    for attr in attrs {
                        let translated_name = ssr_attr_name(attr.name);
                        if attr.name == "dangerous_inner_html" {
                            inner_html = Some(attr);
                        } else if attr.namespace == Some("style") {
                            accumulated_dynamic_styles.push(attr);
                        } else if BOOL_ATTRS.contains(&translated_name) {
                            if truthy(&attr.value) {
                                write_attribute(buf, attr)?;
                            }
                        } else if !matches!(attr.value, AttributeValue::Listener(_)) {
                            write_attribute(buf, attr)?;
                        }
                    }
                }
                Segment::Node { escape_text } => {
                    let escaped = escape_text.should_escape(parent_escaped);
                    let slot = dynamic_nodes
                        .next()
                        .expect("SSR node segment must point at a dynamic node");
                    dynamic_node_idx += 1;
                    match &*slot {
                        DynamicNode::Component(node) => {
                            if let Some(render_components) = self.render_components.clone() {
                                let scope_id = node.mounted_scope_id(slot, template, dom).unwrap();

                                render_components(self, &mut buf, dom, scope_id)?;
                            } else {
                                let scope = node.mounted_scope(slot, template, dom).unwrap();
                                let node = scope.try_mounted_root_node().unwrap();
                                self.render_template(buf, dom, node, escaped)?
                            }
                        }
                        DynamicNode::Text(text) => {
                            if escaped {
                                write_escaped_html_text(buf, &text.value)?;
                            } else {
                                write!(buf, "{}", text.value)?;
                            }
                        }
                        DynamicNode::Fragment(_) => {
                            let mounted_children = template.mounted_fragment_children(slot, dom);

                            for child in mounted_children {
                                self.render_template(buf, dom, child, escaped)?;
                            }
                        }
                    }
                }

                Segment::PreRendered(contents) => write!(buf, "{contents}")?,
                Segment::PreRenderedMaybeEscaped {
                    value,
                    renderer_if_escaped,
                } => {
                    if *renderer_if_escaped == parent_escaped {
                        write!(buf, "{value}")?;
                    }
                }

                Segment::StyleMarker { inside_style_tag } => {
                    if !accumulated_dynamic_styles.is_empty() {
                        // if we are inside a style tag, we don't need to write the style attribute
                        if !*inside_style_tag {
                            write!(buf, " style=\"")?;
                        }
                        for attr in &accumulated_dynamic_styles {
                            write!(buf, "{}:", attr.name)?;
                            write_value_unquoted(buf, &attr.value)?;
                            write!(buf, ";")?;
                        }
                        if !*inside_style_tag {
                            write!(buf, "\"")?;
                        }

                        // clear the accumulated styles
                        accumulated_dynamic_styles.clear();
                    }
                }

                Segment::InnerHtmlMarker => {
                    if let Some(inner_html) = inner_html.take() {
                        let inner_html = &inner_html.value;
                        match inner_html {
                            AttributeValue::Text(value) => write!(buf, "{}", value)?,
                            AttributeValue::Bool(value) => write!(buf, "{}", value)?,
                            AttributeValue::Float(f) => write!(buf, "{}", f)?,
                            AttributeValue::Int(i) => write!(buf, "{}", i)?,
                            _ => {}
                        }
                    }
                }
                Segment::CompensateLeadingNewline => {
                    let remaining_nodes = template
                        .vnode()
                        .dynamic_anchors()
                        .flat_map(|anchor| anchor.nodes())
                        .skip(dynamic_node_idx);
                    if next_rendered_char_is_newline(
                        &entry.segments[segment_idx + 1..],
                        remaining_nodes,
                        template,
                        dom,
                        parent_escaped,
                    ) {
                        buf.write_char('\n')?;
                    }
                }
            }
        }

        Ok(())
    }
}

#[test]
fn to_string_works() {
    use dioxus_core::prelude::*;

    fn app() -> Element {
        let dynamic = 123;
        let dyn2 = "</diiiiiiiiv>"; // this should be escaped

        rsx! {
            div { class: "asdasdasd", class: "asdasdasd", id: "id-{dynamic}",
                "Hello world 1 -->"
                "{dynamic}"
                "<-- Hello world 2"
                div { "nest 1" }
                div {}
                div { "nest 2" }
                "{dyn2}"
                for i in (0..5) {
                    div { "finalize {i}" }
                }
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();

    let mut renderer = Renderer::new();
    let out = renderer.render(&dom);

    assert_eq!(
        out,
        "<div class=\"asdasdasd asdasdasd\" id=\"id-123\">Hello world 1 --&#62;123&#60;-- Hello world 2<div>nest 1</div><div></div><div>nest 2</div>&#60;/diiiiiiiiv&#62;<div>finalize 0</div><div>finalize 1</div><div>finalize 2</div><div>finalize 3</div><div>finalize 4</div></div>"
    );
}

#[test]
fn empty_for_loop_works() {
    use dioxus_core::prelude::*;

    fn app() -> Element {
        rsx! {
            div { class: "asdasdasd",
                for _ in (0..5) {

                }
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();

    let mut renderer = Renderer::new();
    let out = renderer.render(&dom);

    assert_eq!(out, "<div class=\"asdasdasd\"></div>");
}

#[test]
fn empty_render_works() {
    use dioxus_core::prelude::*;

    fn app() -> Element {
        rsx! {}
    }

    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();

    let mut renderer = Renderer::new();
    let out = renderer.render(&dom);
    assert_eq!(out, "");
}

pub(crate) const BOOL_ATTRS: &[&str] = &[
    "allowfullscreen",
    "allowpaymentrequest",
    "async",
    "autofocus",
    "autoplay",
    "checked",
    "controls",
    "default",
    "defer",
    "disabled",
    "formnovalidate",
    "hidden",
    "inert",
    "ismap",
    "itemscope",
    "loop",
    "multiple",
    "muted",
    "nomodule",
    "novalidate",
    "open",
    "playsinline",
    "readonly",
    "required",
    "reversed",
    "selected",
    "truespeed",
    "webkitdirectory",
];

pub(crate) fn str_truthy(value: &str) -> bool {
    !value.is_empty() && value != "0" && value.to_lowercase() != "false"
}

pub(crate) fn truthy(value: &AttributeValue) -> bool {
    match value {
        AttributeValue::Text(value) => str_truthy(value),
        AttributeValue::Bool(value) => *value,
        AttributeValue::Int(value) => *value != 0,
        AttributeValue::Float(value) => *value != 0.0,
        _ => false,
    }
}

/// Translate Dioxus virtual attribute names to their HTML equivalents for SSR.
pub(crate) fn ssr_attr_name(name: &str) -> &str {
    match name {
        "initial_value" => "value",
        "initial_checked" => "checked",
        "initial_selected" => "selected",
        other => other,
    }
}

pub(crate) fn write_attribute<W: Write + ?Sized>(
    buf: &mut W,
    attr: &Attribute,
) -> std::fmt::Result {
    let name = ssr_attr_name(attr.name);
    match &attr.value {
        AttributeValue::Text(value) => write!(
            buf,
            " {name}=\"{}\"",
            askama_escape::escape(value, askama_escape::Html)
        ),
        AttributeValue::Bool(value) => write!(buf, " {name}={value}"),
        AttributeValue::Int(value) => write!(buf, " {name}={value}"),
        AttributeValue::Float(value) => write!(buf, " {name}={value}"),
        _ => Ok(()),
    }
}

/// Escape HTML text for SSR, also encoding `\r` as `&#13;` so the HTML parser's
/// input stream preprocessing does not normalize `\r\n` or `\r` to `\n` and
/// desynchronize merged text node lengths during hydration.
pub(crate) fn write_escaped_html_text<W: Write + ?Sized>(
    buf: &mut W,
    text: &str,
) -> std::fmt::Result {
    if !text.contains('\r') {
        return write!(buf, "{}", askama_escape::escape(text, askama_escape::Html));
    }
    for (i, part) in text.split('\r').enumerate() {
        if i > 0 {
            buf.write_str("&#13;")?;
        }
        write!(buf, "{}", askama_escape::escape(part, askama_escape::Html))?;
    }
    Ok(())
}

pub(crate) fn escape_html_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    write_escaped_html_text(&mut out, text).unwrap();
    out
}

fn next_rendered_char_is_newline<'a>(
    remaining_segments: &[Segment],
    mut dynamic_nodes: impl Iterator<Item = DynamicNodeSlot<'a>>,
    template: MountedVNode<'a>,
    dom: &'a VirtualDom,
    parent_escaped: bool,
) -> bool {
    for segment in remaining_segments {
        match segment {
            Segment::Node { .. } => {
                let Some(slot) = dynamic_nodes.next() else {
                    return false;
                };
                if let Some(ch) = leading_char_of_dynamic_node(slot, template, dom) {
                    return ch == '\n';
                }
            }
            Segment::PreRendered(contents) => {
                if let Some(ch) = contents.chars().next() {
                    return ch == '\n';
                }
            }
            Segment::PreRenderedMaybeEscaped {
                value,
                renderer_if_escaped,
            } => {
                if *renderer_if_escaped == parent_escaped
                    && let Some(ch) = value.chars().next()
                {
                    return ch == '\n';
                }
            }
            Segment::Attr
            | Segment::StyleMarker { .. }
            | Segment::InnerHtmlMarker
            | Segment::CompensateLeadingNewline => return false,
        }
    }
    false
}

fn leading_char_of_dynamic_node<'a>(
    slot: DynamicNodeSlot<'a>,
    template: MountedVNode<'a>,
    dom: &'a VirtualDom,
) -> Option<char> {
    match &*slot {
        DynamicNode::Text(text) => text.value.chars().next(),
        DynamicNode::Fragment(_) => {
            for child in template.mounted_fragment_children(slot, dom) {
                if let Some(ch) = leading_char_of_vnode(child, dom) {
                    return Some(ch);
                }
            }
            None
        }
        DynamicNode::Component(node) => {
            let scope = node.mounted_scope(slot, template, dom)?;
            let root = scope.try_mounted_root_node()?;
            leading_char_of_vnode(root, dom)
        }
    }
}

fn leading_char_of_vnode<'a>(vnode: MountedVNode<'a>, dom: &'a VirtualDom) -> Option<char> {
    for child in vnode.vnode().children() {
        match child {
            VNodeChild::Text(text) => {
                if let Some(ch) = text.text().chars().next() {
                    return Some(ch);
                }
            }
            VNodeChild::Element(_) => return Some('<'),
            VNodeChild::Dynamic(anchor) => {
                for slot in anchor.nodes() {
                    if let Some(ch) = leading_char_of_dynamic_node(slot, vnode, dom) {
                        return Some(ch);
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn write_value_unquoted<W: Write + ?Sized>(
    buf: &mut W,
    value: &AttributeValue,
) -> std::fmt::Result {
    match value {
        AttributeValue::Text(value) => {
            write!(buf, "{}", askama_escape::escape(value, askama_escape::Html))
        }
        AttributeValue::Bool(value) => write!(buf, "{}", value),
        AttributeValue::Int(value) => write!(buf, "{}", value),
        AttributeValue::Float(value) => write!(buf, "{}", value),
        _ => Ok(()),
    }
}
