#[component]
fn SidebarSection() -> Element {
    rsx! {
        if let Some(url) = &link.location {
            "hi {url}"
        }

        if let LoginMode::ExistingUser | LoginMode::NewUser = *mode.read() {
            "Login"
        }

        if val.is_empty() {
            "No content"
        }
    }
}
