use super::WebEventExt;
use crate::WebFileData;
use dioxus_html::{FileData, FormValue, HasFileData, HasFormData};
use js_sys::Array;
use std::any::Any;
use wasm_bindgen::{JsCast, prelude::wasm_bindgen};
use web_sys::{Element, Event, FileReader, HtmlFormElement, HtmlInputElement};

pub(crate) struct WebFormData {
    element: Element,
    event: Event,
}

impl WebEventExt for dioxus_html::FormData {
    type WebEvent = Event;

    #[inline(always)]
    fn try_as_web_event(&self) -> Option<Self::WebEvent> {
        self.downcast::<Event>().cloned()
    }
}

impl WebFormData {
    pub fn new(element: Element, event: Event) -> Self {
        Self { element, event }
    }
}

impl HasFormData for WebFormData {
    fn value(&self) -> String {
        super::editable_element_value(&self.element)
            .expect("only an InputElement or TextAreaElement or an element with contenteditable=true can have an oninput event listener")
    }

    fn values(&self) -> Vec<(String, FormValue)> {
        if let Some(form) = self.element.dyn_ref::<HtmlFormElement>() {
            return form_values(form);
        }

        let mut values = Vec::new();
        if let Some(select) = self.element.dyn_ref::<web_sys::HtmlSelectElement>() {
            // try to fill in select element values
            let options = get_select_data(select);
            for option in &options {
                values.push((select.name(), FormValue::Text(option.clone())));
            }
        }

        values
    }

    fn as_any(&self) -> &dyn Any {
        &self.event as &dyn Any
    }

    fn valid(&self) -> bool {
        self.event
            .target()
            .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            .map(|input| input.check_validity())
            .unwrap_or(true)
    }
}

impl HasFileData for WebFormData {
    fn files(&self) -> Vec<FileData> {
        let Some(target) = self.event.target() else {
            return Vec::new();
        };
        if let Some(form) = target.dyn_ref::<HtmlFormElement>() {
            return form_values(form)
                .into_iter()
                .filter_map(|(_, value)| match value {
                    FormValue::File(file) => file,
                    FormValue::Text(_) => None,
                })
                .collect();
        }
        target
            .dyn_ref::<HtmlInputElement>()
            .and_then(HtmlInputElement::files)
            .map(crate::files::WebFileEngine::new)
            .map(|engine| engine.to_files())
            .unwrap_or_default()
    }
}

fn form_values(form: &HtmlFormElement) -> Vec<(String, FormValue)> {
    let form_data = web_sys::FormData::new_with_form(form).unwrap();
    let mut values = Vec::new();

    for entry in form_data.entries().into_iter().flatten() {
        if let Ok(array) = entry.dyn_into::<Array>()
            && let Some(name) = array.get(0).as_string()
        {
            let value = array.get(1);
            if let Some(file) = value.dyn_ref::<web_sys::File>() {
                if file.name().is_empty() {
                    values.push((name, FormValue::File(None)));
                } else {
                    let data = WebFileData::new(file.clone(), FileReader::new().unwrap());
                    let as_file = FileData::new(data);

                    values.push((name, FormValue::File(Some(as_file))));
                }
            } else if let Some(s) = value.as_string() {
                values.push((name, FormValue::Text(s)));
            }
        }
    }

    values
}

// web-sys does not expose the keys api for select data, so we need to manually bind to it
#[wasm_bindgen(inline_js = r#"
export function get_select_data(select) {
    let values = [];
    for (let i = 0; i < select.options.length; i++) {
      let option = select.options[i];
      if (option.selected) {
        values.push(option.value.toString());
      }
    }

    return values;
}
"#)]
extern "C" {
    fn get_select_data(select: &web_sys::HtmlSelectElement) -> Vec<String>;
}
