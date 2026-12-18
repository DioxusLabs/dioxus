use dioxus::prelude::*;
use dioxus_desktop::window;

#[path = "./utils.rs"]
mod utils;

pub fn main() {
    #[cfg(not(windows))]
    utils::check_app_exits(app);
}

fn app() -> Element {
    rsx! {
        input {
            onmounted: move |event| async move {
                event.set_focus(true).await.unwrap();
                event.set_focus(false).await.unwrap();
                window().close();
            },
        }
    }
}
