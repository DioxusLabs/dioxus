rsx! {
    Link { class: "a", class: "b", to: "/", "home" }
    Link { class: "a", class: if x { "b" }, to: "/", "home" }
}
