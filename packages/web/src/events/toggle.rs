use super::{Synthetic, WebEventExt};
use dioxus_html::HasToggleData;

impl HasToggleData for Synthetic<web_sys::ToggleEvent> {
    fn as_any(&self) -> &dyn std::any::Any {
        &self.event
    }
}

impl WebEventExt for dioxus_html::ToggleData {
    type WebEvent = web_sys::ToggleEvent;

    #[inline(always)]
    fn try_as_web_event(&self) -> Option<Self::WebEvent> {
        self.downcast::<web_sys::ToggleEvent>().cloned()
    }
}
