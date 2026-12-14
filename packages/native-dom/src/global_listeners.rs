//! Listeners attached to the window or the document rather than to an element.

use blitz_traits::events::DomEventKind;
use dioxus_html::{
    EventTargetKind, GlobalEventCallback, GlobalListenerOptions, GlobalListenerRegistration,
    GlobalListeners,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    str::FromStr,
};

pub(crate) struct GlobalListener {
    id: u64,
    kind: DomEventKind,
    pub(crate) target: EventTargetKind,
    pub(crate) options: GlobalListenerOptions,
    pub(crate) callback: GlobalEventCallback,
}

/// The window and document listeners of one [`DioxusDocument`](crate::DioxusDocument).
///
/// The document's event handler runs them around the element handlers of each event: window
/// then document during capture, document then window during bubble.
#[derive(Default)]
pub(crate) struct NativeGlobalListeners {
    next_id: Cell<u64>,
    listeners: RefCell<Vec<Rc<GlobalListener>>>,
}

impl NativeGlobalListeners {
    /// The listeners for an event kind, in registration order.
    pub(crate) fn listeners_for(&self, kind_discriminant: u8) -> Vec<Rc<GlobalListener>> {
        self.listeners
            .borrow()
            .iter()
            .filter(|listener| listener.kind.discriminant() == kind_discriminant)
            .cloned()
            .collect()
    }

    fn add(
        self: &Rc<Self>,
        target: EventTargetKind,
        name: &'static str,
        options: &GlobalListenerOptions,
        callback: GlobalEventCallback,
    ) -> Option<GlobalListenerRegistration> {
        // TODO: window `resize` needs a viewport resize event from blitz. `DomEventKind::Resize`
        // is the element resize observer's event.
        let kind = DomEventKind::from_str(name)
            .ok()
            .filter(|kind| *kind != DomEventKind::Resize)?;
        let id = self.next_id.replace(self.next_id.get() + 1);
        self.listeners.borrow_mut().push(Rc::new(GlobalListener {
            id,
            kind,
            target,
            options: *options,
            callback,
        }));
        let this = Rc::downgrade(self);
        Some(GlobalListenerRegistration::new(move || {
            if let Some(this) = this.upgrade() {
                this.listeners
                    .borrow_mut()
                    .retain(|listener| listener.id != id);
            }
        }))
    }
}

/// The root context handed to the vdom.
pub(crate) struct GlobalListenersContext(pub(crate) Rc<NativeGlobalListeners>);

impl GlobalListeners for GlobalListenersContext {
    fn add_window_listener(
        &self,
        name: &'static str,
        options: &GlobalListenerOptions,
        callback: GlobalEventCallback,
    ) -> Option<GlobalListenerRegistration> {
        self.0.add(EventTargetKind::Window, name, options, callback)
    }

    fn add_document_listener(
        &self,
        name: &'static str,
        options: &GlobalListenerOptions,
        callback: GlobalEventCallback,
    ) -> Option<GlobalListenerRegistration> {
        self.0
            .add(EventTargetKind::Document, name, options, callback)
    }
}
