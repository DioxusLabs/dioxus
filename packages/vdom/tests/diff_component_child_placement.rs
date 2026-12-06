//! Placement scans that cross a component while its parent template is mid-diff.
//!
//! A component renders `[header, {children}]`. In one render the header drops and the
//! children change template. Diffing the header fragment commits its new (empty) child
//! mount first; placing the new children then scans back through the component's root,
//! which must pair each vnode with the mount it was committed to.
use dioxus_core::prelude::*;
use dioxus_renderer_oracle::RendererOracle;
use dioxus_vdom::{ScopeId, generation};

#[test]
fn header_drops_while_component_children_change_template() {
    #[component]
    fn Child() -> Element {
        rsx! { div {} }
    }

    #[component]
    fn Layout(header: bool, children: Element) -> Element {
        rsx! {
            div {
                if header {
                    span {}
                }
                {children}
            }
        }
    }

    // Even generations: header shown, children = div. Odd: no header, children = Child.
    fn app() -> Element {
        let even = generation() % 2 == 0;
        let body = if even {
            rsx! { div {} }
        } else {
            rsx! { Child {} }
        };
        rsx! {
            Layout { header: even,
                if false {
                    p {}
                } else {
                    {body}
                }
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches_vdom(&dom);

    for _ in 0..4 {
        dom.mark_dirty(ScopeId::APP);
        oracle.render(&mut dom);
        oracle.assert_matches_vdom(&dom);
    }
}
