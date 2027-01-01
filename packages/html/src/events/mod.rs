#![doc = include_str!("../../docs/event_handlers.md")]

use std::any::Any;
use std::sync::RwLock;

static EVENT_CONVERTER: RwLock<Option<Box<dyn HtmlEventConverter>>> = RwLock::new(None);

#[inline]
pub fn set_event_converter(converter: Box<dyn HtmlEventConverter>) {
    *EVENT_CONVERTER.write().unwrap() = Some(converter);
}

/// Replaces the active global [`HtmlEventConverter`], returning the previously installed converter if any.
///
/// Do not call this from inside an [`HtmlEventConverter`] method, as the global converter lock is held during conversion.
#[inline]
pub fn swap_event_converter(
    converter: Box<dyn HtmlEventConverter>,
) -> Option<Box<dyn HtmlEventConverter>> {
    EVENT_CONVERTER.write().unwrap().replace(converter)
}

/// Atomically updates the active global [`HtmlEventConverter`], passing the previously installed converter into `f`.
///
/// This enables embedded or secondary renderers to wrap an existing host converter without losing host event handling.
/// Do not call this from inside an [`HtmlEventConverter`] method, as the global converter lock is held during conversion.
#[inline]
pub fn update_event_converter(
    f: impl FnOnce(Option<Box<dyn HtmlEventConverter>>) -> Box<dyn HtmlEventConverter>,
) {
    let mut guard = EVENT_CONVERTER.write().unwrap();
    let prev = guard.take();
    *guard = Some(f(prev));
}

#[inline]
pub(crate) fn with_event_converter<F, R>(f: F) -> R
where
    F: FnOnce(&dyn HtmlEventConverter) -> R,
{
    let converter = EVENT_CONVERTER.read().unwrap();
    f(converter.as_ref().unwrap().as_ref())
}

/// A platform specific event.
pub struct PlatformEventData {
    event: Box<dyn Any>,
}

impl PlatformEventData {
    pub fn new(event: Box<dyn Any>) -> Self {
        Self { event }
    }

    pub fn inner(&self) -> &Box<dyn Any> {
        &self.event
    }

    pub fn downcast<T: 'static>(&self) -> Option<&T> {
        self.event.downcast_ref::<T>()
    }

    pub fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.event.downcast_mut::<T>()
    }

    pub fn into_inner<T: 'static>(self) -> Option<T> {
        self.event.downcast::<T>().ok().map(|e| *e)
    }
}

/// Marker for event handlers provided as closures.
pub struct EventClosureMarker<Marker>(std::marker::PhantomData<Marker>);

/// Marker for event handlers provided as listener callbacks.
#[doc(hidden)]
pub struct EventListenerMarker;

/// Marker for event handlers provided as callbacks.
#[doc(hidden)]
pub struct EventCallbackMarker;

/// A value that can be converted into a platform event listener.
pub trait EventHandlerValue<Data, Marker>
where
    Data: for<'a> From<&'a PlatformEventData> + 'static,
{
    /// Convert this handler into a platform event listener.
    fn into_platform_listener(self) -> ::dioxus_vdom::ListenerCallback<PlatformEventData>;
}

impl<Data, Function, Spawn, Marker> EventHandlerValue<Data, EventClosureMarker<Marker>> for Function
where
    Data: for<'a> From<&'a PlatformEventData> + 'static,
    Function: FnMut(::dioxus_vdom::Event<Data>) -> Spawn + 'static,
    Spawn: ::dioxus_vdom::SpawnIfAsync<Marker> + 'static,
{
    fn into_platform_listener(mut self) -> ::dioxus_vdom::ListenerCallback<PlatformEventData> {
        ::dioxus_vdom::ListenerCallback::new(
            move |event: ::dioxus_vdom::Event<PlatformEventData>| {
                self(event.map(|data| Data::from(data)))
            },
        )
    }
}

impl<Data> EventHandlerValue<Data, EventListenerMarker> for ::dioxus_vdom::ListenerCallback<Data>
where
    Data: for<'a> From<&'a PlatformEventData> + 'static,
{
    fn into_platform_listener(self) -> ::dioxus_vdom::ListenerCallback<PlatformEventData> {
        let options = self.options();
        let listener = self.with_options(::dioxus_vdom::ListenerOptions::default());
        ::dioxus_vdom::ListenerCallback::new(
            move |event: ::dioxus_vdom::Event<PlatformEventData>| {
                listener.call(event.map(|data| Data::from(data)).into_any());
            },
        )
        .with_options(options)
    }
}

impl<Data> EventHandlerValue<Data, EventCallbackMarker>
    for ::dioxus_vdom::Callback<::dioxus_vdom::Event<Data>>
where
    Data: for<'a> From<&'a PlatformEventData> + 'static,
{
    fn into_platform_listener(self) -> ::dioxus_vdom::ListenerCallback<PlatformEventData> {
        ::dioxus_vdom::ListenerCallback::new(
            move |event: ::dioxus_vdom::Event<PlatformEventData>| {
                self.call(event.map(|data| Data::from(data)));
            },
        )
    }
}

pub(crate) fn event_attribute<Data, Marker>(
    name: &'static str,
    event_handler: impl EventHandlerValue<Data, Marker>,
) -> ::dioxus_vdom::Attribute
where
    Data: for<'a> From<&'a PlatformEventData> + 'static,
{
    platform_listener_attribute(name, event_handler.into_platform_listener())
}

pub(crate) fn event_attribute_with_options<Data, Marker>(
    name: &'static str,
    options: ::dioxus_vdom::ListenerOptions,
    event_handler: impl EventHandlerValue<Data, Marker>,
) -> ::dioxus_vdom::Attribute
where
    Data: for<'a> From<&'a PlatformEventData> + 'static,
{
    platform_listener_attribute(
        name,
        event_handler.into_platform_listener().with_options(options),
    )
}

fn platform_listener_attribute(
    name: &'static str,
    listener: ::dioxus_vdom::ListenerCallback<PlatformEventData>,
) -> ::dioxus_vdom::Attribute {
    ::dioxus_vdom::Attribute::new(
        name,
        ::dioxus_vdom::AttributeValue::Listener(listener.erase()),
        None,
        false,
    )
}

mod generated;

mod animation;
mod before_input;
mod cancel;
mod clipboard;
mod composition;
mod drag;
mod focus;
mod form;
mod keyboard;
mod load;
mod media;
mod mounted;
mod mouse;
mod pointer;
mod resize;
mod scroll;
mod selection;
mod toggle;
mod touch;
mod transition;
mod visible;
mod wheel;

pub use animation::*;
pub use before_input::*;
pub use cancel::*;
pub use clipboard::*;
pub use composition::*;
pub use drag::*;
pub use focus::*;
pub use form::*;
pub use generated::*;
pub use keyboard::*;
pub use load::*;
pub use media::*;
pub use mounted::*;
pub use mouse::*;
pub use pointer::*;
pub use resize::*;
pub use scroll::*;
pub use selection::*;
pub use toggle::*;
pub use touch::*;
pub use transition::*;
pub use visible::*;
pub use wheel::*;
