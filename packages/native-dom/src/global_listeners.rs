//! Listeners attached to the window or the document rather than to an element.

use blitz_traits::events::DomEventKind;
use dioxus_html::{
    GlobalEventCallback, GlobalListenerOptions, GlobalListenerRegistration, GlobalListeners,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    str::FromStr,
};

pub(crate) struct GlobalListener {
    id: u64,
    pub(crate) options: GlobalListenerOptions,
    pub(crate) callback: GlobalEventCallback,
}

/// The listeners of one target for one event kind, in registration order.
///
/// Shared so that dispatch can hold the list while a callback adds or removes listeners.
pub(crate) type ListenerList = Rc<Vec<Rc<GlobalListener>>>;

/// The listeners of one target, keyed by the discriminant of their event kind.
type TargetListeners = RefCell<HashMap<u8, ListenerList>>;

/// The window and document listeners of one event kind.
pub(crate) struct EventListeners {
    pub(crate) window: Option<ListenerList>,
    pub(crate) document: Option<ListenerList>,
}

impl EventListeners {
    pub(crate) fn is_empty(&self) -> bool {
        self.window.is_none() && self.document.is_none()
    }
}

/// The window and document listeners of one [`DioxusDocument`](crate::DioxusDocument).
///
/// The document's event handler runs them around the element handlers of each event: window
/// then document during capture, document then window during bubble.
#[derive(Default)]
pub(crate) struct NativeGlobalListeners {
    next_id: Cell<u64>,
    window: TargetListeners,
    document: TargetListeners,
}

impl NativeGlobalListeners {
    /// The listeners for an event kind.
    pub(crate) fn listeners_for(&self, kind_discriminant: u8) -> EventListeners {
        EventListeners {
            window: self.window.borrow().get(&kind_discriminant).cloned(),
            document: self.document.borrow().get(&kind_discriminant).cloned(),
        }
    }

    fn add(
        self: &Rc<Self>,
        target: fn(&Self) -> &TargetListeners,
        kind: DomEventKind,
        options: &GlobalListenerOptions,
        callback: GlobalEventCallback,
    ) -> GlobalListenerRegistration {
        let kind = kind.discriminant();
        let id = self.next_id.replace(self.next_id.get() + 1);
        let listener = Rc::new(GlobalListener {
            id,
            options: *options,
            callback,
        });
        Rc::make_mut(target(self).borrow_mut().entry(kind).or_default()).push(listener);
        let this = Rc::downgrade(self);
        GlobalListenerRegistration::new(move || {
            let Some(this) = this.upgrade() else { return };
            let mut listeners = target(&this).borrow_mut();
            if let Some(list) = listeners.get_mut(&kind) {
                Rc::make_mut(list).retain(|listener| listener.id != id);
                if list.is_empty() {
                    listeners.remove(&kind);
                }
            }
        })
    }
}

/// The Blitz event a global listener for `name` listens to.
fn event_kind(name: &str) -> Option<DomEventKind> {
    // Blitz's `resize` is the element resize observer's event. The window's is `windowresize`.
    match name {
        "resize" | "windowresize" => None,
        _ => DomEventKind::from_str(name).ok(),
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
        let kind = match name {
            "resize" => DomEventKind::WindowResize,
            _ => event_kind(name)?,
        };
        Some(self.0.add(|this| &this.window, kind, options, callback))
    }

    fn add_document_listener(
        &self,
        name: &'static str,
        options: &GlobalListenerOptions,
        callback: GlobalEventCallback,
    ) -> Option<GlobalListenerRegistration> {
        let kind = event_kind(name)?;
        Some(self.0.add(|this| &this.document, kind, options, callback))
    }
}
