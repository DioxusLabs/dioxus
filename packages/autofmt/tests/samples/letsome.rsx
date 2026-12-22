#[component]
fn SidebarSection() -> Element {
    rsx! {
        if let Some(url) = &link.location {
            "hi {url}"
        }

        if val.is_empty() {
            "No content"
        }

        if let LoginMode::ExistingUser | LoginMode::NewUser = *mode.read() {
            "Login"
        }

        div { class: if let Mode::A | Mode::B = *mode.read() { "a" } else { "b" } }
    }
}
