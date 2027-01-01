use crate::unified_bindings::Interpreter as Channel;
use dioxus_html::event_bubbles;
use dioxus_vdom::WriteMutations;

/// The state needed to apply mutations to a channel. This state should be kept across all mutations for the app
#[derive(Default)]
pub struct MutationState {
    /// The channel that we are applying mutations to
    channel: Channel,
}

impl MutationState {
    pub fn export_memory(&mut self) -> Vec<u8> {
        let bytes: Vec<_> = self.channel.export_memory().collect();
        self.channel.reset();
        bytes
    }

    pub fn write_memory_into(&mut self, buffer: &mut Vec<u8>) {
        buffer.extend(self.channel.export_memory());
        self.channel.reset();
    }
}

impl WriteMutations for MutationState {
    fn push_id(&mut self, id: dioxus_vdom::ElementId) {
        self.channel.push_id(id.raw() as u32);
    }

    fn set_id(&mut self, id: dioxus_vdom::ElementId) {
        self.channel.set_id(id.raw() as u32);
    }

    fn child(&mut self, index: usize) {
        self.channel.child(index as u32);
    }

    fn pop(&mut self) {
        self.channel.pop();
    }

    fn create_element(&mut self, tag: &str, ns: Option<&str>) {
        self.channel.create_element_top(tag, ns.unwrap_or_default());
    }

    fn create_text(&mut self, value: &str) {
        self.channel.create_text(value);
    }

    fn clone(&mut self) {
        self.channel.clone_node();
    }

    fn append_children(&mut self, m: usize) {
        self.channel.append_children_top(m as u16);
    }

    fn replace_with(&mut self, m: usize) {
        self.channel.replace_top_with(m as u16);
    }

    fn insert_after(&mut self, m: usize) {
        self.channel.insert_after_top(m as u16);
    }

    fn insert_before(&mut self, m: usize) {
        self.channel.insert_before_top(m as u16);
    }

    fn set_attribute(
        &mut self,
        name: &str,
        ns: Option<&str>,
        value: dioxus_vdom::BorrowedAttributeValue<'_>,
    ) {
        match value {
            dioxus_vdom::BorrowedAttributeValue::Text(txt) => {
                self.channel
                    .set_current_attribute(name, txt, ns.unwrap_or_default())
            }
            dioxus_vdom::BorrowedAttributeValue::Float(f) => {
                self.channel
                    .set_current_attribute(name, &f.to_string(), ns.unwrap_or_default())
            }
            dioxus_vdom::BorrowedAttributeValue::Int(n) => {
                self.channel
                    .set_current_attribute(name, &n.to_string(), ns.unwrap_or_default())
            }
            dioxus_vdom::BorrowedAttributeValue::Bool(b) => self.channel.set_current_attribute(
                name,
                if b { "true" } else { "false" },
                ns.unwrap_or_default(),
            ),
            dioxus_vdom::BorrowedAttributeValue::None => self
                .channel
                .remove_current_attribute(name, ns.unwrap_or_default()),
            dioxus_vdom::BorrowedAttributeValue::Any(_) => {
                tracing::error!(
                    "Attribute `{name}` was set to an `AttributeValue::Any`, which HTML elements can't render. The attribute will be ignored; pass a string, number or bool instead."
                );
                self.channel
                    .remove_current_attribute(name, ns.unwrap_or_default())
            }
        }
    }

    fn set_text(&mut self, value: &str) {
        self.channel.set_top_text(value);
    }

    fn add_event_listener(&mut self, name: &str) {
        // note that we use the foreign event listener here instead of the native one
        // the native method assumes we have direct access to the dom, which we don't.
        self.channel
            .foreign_top_event_listener(name, event_bubbles(name) as u8);
    }

    fn remove_event_listener(&mut self, name: &str) {
        self.channel
            .remove_top_event_listener(name, event_bubbles(name) as u8);
    }

    fn remove(&mut self) {
        self.channel.remove_top();
    }
}
