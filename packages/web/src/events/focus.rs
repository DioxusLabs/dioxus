use dioxus_html::{HasFocusData, MountedData};

use super::{Synthetic, WebEventExt};

impl HasFocusData for Synthetic<web_sys::FocusEvent> {
    fn related_target(&self) -> Option<MountedData> {
        #[cfg(feature = "mounted")]
        {
            use wasm_bindgen::JsCast;

            self.event
                .related_target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                .map(|element| Synthetic::new(element).into())
        }

        #[cfg(not(feature = "mounted"))]
        {
            None
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        &self.event
    }
}

impl WebEventExt for dioxus_html::FocusData {
    type WebEvent = web_sys::FocusEvent;

    #[inline(always)]
    fn try_as_web_event(&self) -> Option<Self::WebEvent> {
        self.downcast::<web_sys::FocusEvent>().cloned()
    }
}
