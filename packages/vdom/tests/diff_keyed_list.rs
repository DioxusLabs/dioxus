//! Diffing Tests
//!
//! These tests only verify that the diffing algorithm works properly for single components.
//!
//! It does not validate that component lifecycles work properly. This is done in another test file.

use dioxus_core::prelude::*;
use dioxus_renderer_oracle::{
    EditSummary, OracleNodeId, RendererOracle, SnapshotAttr, SnapshotNode,
};
use dioxus_vdom::generation;

/// Should result in moves, but not removals or additions
#[test]
fn keyed_diffing_out_of_order() {
    fn app() -> Element {
        let order = match generation() % 2 {
            0 => &[0, 1, 2, 3, /**/ 4, 5, 6, /**/ 7, 8, 9],
            1 => &[0, 1, 2, 3, /**/ 6, 4, 5, /**/ 7, 8, 9],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[0, 1, 2, 3, 6, 4, 5, 7, 8, 9]);
    assert_move_only(summary);
}

/// Should result in moves only
#[test]
fn keyed_diffing_out_of_order_adds() {
    fn app() -> Element {
        let order = match generation() % 2 {
            0 => &[/**/ 4, 5, 6, 7, 8 /**/],
            1 => &[/**/ 8, 7, 4, 5, 6 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7, 8]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[8, 7, 4, 5, 6]);
    assert_move_only(summary);
}

/// Should result in moves only
#[test]
fn keyed_diffing_out_of_order_adds_3() {
    fn app() -> Element {
        let order = match generation() % 2 {
            0 => &[/**/ 4, 5, 6, 7, 8 /**/],
            1 => &[/**/ 4, 8, 7, 5, 6 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7, 8]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 8, 7, 5, 6]);
    assert_move_only(summary);
}

/// Should result in moves only
#[test]
fn keyed_diffing_out_of_order_adds_4() {
    fn app() -> Element {
        let order = match generation() % 2 {
            0 => &[/**/ 4, 5, 6, 7, 8 /**/],
            1 => &[/**/ 4, 5, 8, 7, 6 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7, 8]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 5, 8, 7, 6]);
    assert_move_only(summary);
}

/// Should result in moves only
#[test]
fn keyed_diffing_out_of_order_adds_5() {
    fn app() -> Element {
        let order = match generation() % 2 {
            0 => &[/**/ 4, 5, 6, 7, 8 /**/],
            1 => &[/**/ 4, 5, 6, 8, 7 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7, 8]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 5, 6, 8, 7]);
    assert_move_only(summary);
}

/// Should add the new keyed nodes without recreating existing keyed nodes.
#[test]
fn keyed_diffing_additions() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[/**/ 4, 5, 6, 7, 8 /**/],
            1 => &[/**/ 4, 5, 6, 7, 8, 9, 10 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7, 8]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn keyed_diffing_additions_and_moves_on_ends() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[/**/ 4, 5, 6, 7 /**/],
            1 => &[/**/ 7, 4, 5, 6, 11, 12 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[7, 4, 5, 6, 11, 12]);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn keyed_diffing_additions_and_moves_in_middle() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[/**/ 1, 2, 3, 4 /**/],
            1 => &[/**/ 4, 1, 7, 8, 2, 5, 6, 3 /**/],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[1, 2, 3, 4]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 1, 7, 8, 2, 5, 6, 3]);
    assert_eq!(summary.loads, 4);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn controlled_keyed_diffing_out_of_order() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[4, 5, 6, 7],
            1 => &[0, 5, 9, 6, 4],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[4, 5, 6, 7]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[0, 5, 9, 6, 4]);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 1);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn controlled_keyed_diffing_out_of_order_max_test() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[0, 1, 2, 3, 4],
            1 => &[3, 0, 1, 10, 2],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[0, 1, 2, 3, 4]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[3, 0, 1, 10, 2]);
    assert_eq!(summary.loads, 1);
    assert_eq!(summary.removes, 1);
    assert_eq!(summary.replaces, 0);
}

// noticed some weird behavior in the desktop interpreter
// just making sure it doesnt happen in the core implementation
#[test]
fn remove_list() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[9, 8, 7, 6, 5],
            1 => &[9, 8],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[9, 8, 7, 6, 5]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[9, 8]);
    assert_eq!(summary.loads, 0);
    assert_eq!(summary.removes, 3);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn no_common_keys() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[1, 2, 3],
            1 => &[4, 5, 6],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    // With no common keys, all 3 old items are removed and 3 new items are loaded.
    let (mut dom, mut oracle, _) = rebuild(app, &[1, 2, 3]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 5, 6]);
    assert_eq!(summary.loads, 3);
    assert_eq!(summary.removes, 3);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn perfect_reverse() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[1, 2, 3, 4, 5, 6, 7, 8],
            1 => &[9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[9, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn old_middle_empty_left_pivot() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[/* */ /* */ 6, 7, 8, 9, 10],
            1 => &[/* */ 4, 5, /* */ 6, 7, 8, 9, 10],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[6, 7, 8, 9, 10]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

#[test]
fn old_middle_empty_right_pivot() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[1, 2, 3, /*       */ 6, 7, 8, 9, 10],
            1 => &[1, 2, 3, /* */ 4, 5, 6, 7, 8, 9, 10 /* */],

            // 0 => &[/* */ 6, 7, 8, 9, 10],
            // 1 => &[/* */ 6, 7, 8, 9, 10, /* */ 4, 5],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|i| {
                rsx! {
                    div { key: "{i}", id: "{i}" }
                }
            })
        })
    }

    let (mut dom, mut oracle, _) = rebuild(app, &[1, 2, 3, 6, 7, 8, 9, 10]);
    let (summary, _) = rerender(&mut dom, &mut oracle, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

/// Regression test for PR #5413
#[test]
fn keyed_list_with_dynamic_placeholder_and_text() {
    fn app() -> Element {
        let g = generation();

        let order: &[_] = match g % 2 {
            0 => &[0, 1],
            1 => &[1, 0],
            _ => unreachable!(),
        };

        rsx!({
            order.iter().map(|id| {
                rsx! {
                    iter_view { key: "{id}", id: *id }
                }
            })
        })
    }

    #[component]
    fn iter_view(id: i32) -> Element {
        let text = if id == 0i32 { Some("hey") } else { None };
        rsx! {
            {text}
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    let rebuild = oracle.rebuild(&mut dom);
    assert_eq!(
        oracle.snapshot(),
        vec![SnapshotNode::Text("hey".to_string())]
    );
    assert_eq!(rebuild.loads, 0);

    dom.mark_dirty(ScopeId::APP);
    let patch = oracle.render(&mut dom);
    assert_eq!(
        oracle.snapshot(),
        vec![SnapshotNode::Text("hey".to_string())]
    );
    assert_eq!(patch, EditSummary::default());
}

#[test]
fn keyed_reorder_with_empty_components_and_text_roots() {
    fn app() -> Element {
        let order: &[_] = match generation() % 2 {
            0 => &[0, 1, 2, 3],
            1 => &[2, 0, 3, 1],
            _ => unreachable!(),
        };

        rsx! {
            div {
                {order.iter().map(|id| rsx! {
                    mixed_row { key: "{id}", id: *id }
                })}
            }
        }
    }

    #[component]
    fn mixed_row(id: i32) -> Element {
        match id {
            0 => rsx! {},
            1 => rsx! { "one" },
            2 => rsx! { span { id: "two", "two" } },
            3 => rsx! {
                "three-a"
                span { id: "three", "three" }
            },
            _ => unreachable!(),
        }
    }

    fn expected_initial() -> Element {
        rsx! {
            div {
                "one"
                span { id: "two", "two" }
                "three-a"
                span { id: "three", "three" }
            }
        }
    }

    fn expected_reordered() -> Element {
        rsx! {
            div {
                span { id: "two", "two" }
                "three-a"
                span { id: "three", "three" }
                "one"
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches(expected_initial);

    dom.mark_dirty(ScopeId::APP);
    let summary = oracle.render(&mut dom);
    oracle.assert_matches(expected_reordered);
    assert_move_only(summary);
}

#[test]
fn keyed_lis_child_that_changes_template_is_placed_not_stable() {
    fn app() -> Element {
        let phase = generation() % 2;
        let order: &[_] = if phase == 0 {
            &["a", "b", "c"]
        } else {
            &["b", "a", "x", "c"]
        };

        rsx!({
            order.iter().map(|id| {
                let id = *id;
                match (id, phase) {
                    ("b", 1) => rsx! { em { key: "{id}", id: "{id}", "{id}" } },
                    _ => rsx! { span { key: "{id}", id: "{id}", "{id}" } },
                }
            })
        })
    }

    fn expected_initial() -> Element {
        rsx! {
            span { id: "a", "a" }
            span { id: "b", "b" }
            span { id: "c", "c" }
        }
    }

    fn expected_reordered() -> Element {
        rsx! {
            em { id: "b", "b" }
            span { id: "a", "a" }
            span { id: "x", "x" }
            span { id: "c", "c" }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches(expected_initial);

    dom.mark_dirty(ScopeId::APP);
    let summary = oracle.render(&mut dom);
    oracle.assert_matches(expected_reordered);
    assert_eq!(summary.loads, 2);
    assert_eq!(summary.removes, 1);
    assert_eq!(summary.replaces, 0);
}

/// Regression test for keyed reorders of anchorless (fragment-rooted) children.
///
/// Each keyed child is a `Fragment` that renders no DOM while empty, so when it gains
/// content the insertion site has to be resolved by walking up to the keyed list and
/// anchoring against a sibling. A child that is stable (kept by the LIS) but moved has
/// its render parent stamped with its *new* fragment index, while placement reads the
/// *old* committed child array - so any reorder anchors the gained content against the
/// wrong sibling and the final DOM order is wrong.
///
/// Old order `[1(empty), 2, 3]` -> new order `[3, 1(now full), 2]`. Keys 1 and 2 are the
/// LIS (stable); key 1 transitions empty -> full while moving from index 0 to index 1.
#[test]
fn keyed_reorder_anchorless_child_gains_content() {
    fn app() -> Element {
        // (key, has_content)
        let order: &[(i32, bool)] = match generation() % 2 {
            0 => &[(1, false), (2, true), (3, true)],
            1 => &[(3, true), (1, true), (2, true)],
            _ => unreachable!(),
        };

        rsx! {
            for (k, full) in order.iter().copied() {
                Fragment { key: "{k}",
                    if full {
                        div { id: "{k}" }
                    }
                }
            }
        }
    }

    fn expected_initial() -> Element {
        rsx! {
            div { id: "2" }
            div { id: "3" }
        }
    }

    fn expected_reordered() -> Element {
        rsx! {
            div { id: "3" }
            div { id: "1" }
            div { id: "2" }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches(expected_initial);

    dom.mark_dirty(ScopeId::APP);
    oracle.render(&mut dom);
    oracle.assert_matches(expected_reordered);
}

#[test]
fn keyed_same_keys_template_change_with_empty_sibling_gaining_content() {
    fn app() -> Element {
        let phase = generation() % 2;
        let keys = ["a", "b"];
        rsx! {
            div {
                "before"
                {keys.iter().copied().map(|k| match (k, phase) {
                    ("a", 0) => rsx! { p { key: "{k}", "a" } },
                    ("a", _) => rsx! { em { key: "{k}", "a" } },
                    ("b", 0) => rsx! { Fragment { key: "{k}" } },
                    ("b", _) => rsx! {
                        Fragment { key: "{k}",
                            span { "b" }
                        }
                    },
                    _ => unreachable!(),
                })}
            }
        }
    }

    fn expected_initial() -> Element {
        rsx! {
            div {
                "before"
                p { "a" }
            }
        }
    }

    fn expected_updated() -> Element {
        rsx! {
            div {
                "before"
                em { "a" }
                span { "b" }
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches(expected_initial);

    dom.mark_dirty(ScopeId::APP);
    oracle.render(&mut dom);
    oracle.assert_matches(expected_updated);
}

#[test]
fn keyed_middle_insert_with_empty_neighbors_and_anchorless_suffix_gain() {
    // Exercises pure middle insertion when:
    // - phase 1: first suffix child is DOM-empty and second suffix child gains content
    // - phase 2: all suffix children are DOM-empty so insertion must scan prefix in reverse
    //   and anchor after `p2` (not `p1`)
    // - phase 3: all prefix and suffix children are DOM-empty so insertion uses fallback
    fn app() -> Element {
        let phase = generation() % 4;
        let items: &[(&str, Option<&str>)] = match phase {
            0 => &[
                ("p1", Some("p1")),
                ("p2", Some("p2")),
                ("s1", None),
                ("s2", None),
            ],
            1 => &[
                ("p1", Some("p1")),
                ("p2", Some("p2")),
                ("ins", Some("ins")),
                ("s1", None),
                ("s2", Some("s2")),
            ],
            2 => &[
                ("p1", Some("p1")),
                ("p2", Some("p2")),
                ("ins2", Some("ins2")),
                ("s1", None),
                ("s2", None),
            ],
            3 => &[
                ("p1", None),
                ("p2", None),
                ("ins3", Some("ins3")),
                ("s1", None),
                ("s2", None),
            ],
            _ => unreachable!(),
        };

        rsx! {
            div {
                "before"
                for (k, label) in items.iter().copied() {
                    Fragment { key: "{k}",
                        if let Some(label) = label {
                            span { id: "{k}", "{label}" }
                        }
                    }
                }
                "after"
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches_vdom(&dom);

    for _ in 0..3 {
        dom.mark_dirty(ScopeId::APP);
        oracle.render(&mut dom);
        oracle.assert_matches_vdom(&dom);
    }
}

#[test]
fn keyed_middle_removal_with_prefix_template_change() {
    // Removing a middle key while a prefix child also changes template leaves `old` middle
    // non-empty and `new` middle empty on the fallback plan path.
    fn app() -> Element {
        let phase = generation() % 2;
        let keys: &[&str] = if phase == 0 {
            &["a", "gone", "c"]
        } else {
            &["a", "c"]
        };
        rsx! {
            div {
                {keys.iter().copied().map(|k| match (k, phase) {
                    ("a", 0) => rsx! { p { key: "{k}", "a" } },
                    ("a", _) => rsx! { em { key: "{k}", "a" } },
                    ("gone", _) => rsx! { span { key: "{k}", "gone" } },
                    ("c", _) => rsx! { p { key: "{k}", "c" } },
                    _ => unreachable!(),
                })}
            }
        }
    }

    fn expected_initial() -> Element {
        rsx! {
            div {
                p { "a" }
                span { "gone" }
                p { "c" }
            }
        }
    }

    fn expected_updated() -> Element {
        rsx! {
            div {
                em { "a" }
                p { "c" }
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches(expected_initial);

    dom.mark_dirty(ScopeId::APP);
    let summary = oracle.render(&mut dom);
    oracle.assert_matches(expected_updated);
    assert_eq!(summary.loads, 1);
    assert_eq!(summary.removes, 2);
}

#[test]
fn keyed_reorder_multiple_runs_with_empty_and_live_stable_anchors() {
    // Old: [0(live), 1(live), 2(empty), 3(live), 4(empty), 5(live), 6(live), 7(empty)]
    // New: [0(live, prefix stable), 6(moved), 2(empty, stable), 5(moved), 1(moved),
    //       3(live, stable), 4(empty, stable), 8(new), 7(empty, stable)]
    // Exercises:
    // - run 1 spanning a DOM-empty stable child (key 2) and ending at live stable child (key 3)
    // - run 2 trailing past DOM-empty stable children (keys 4 and 7) so it must scan backward past
    //   empty key 4 to anchor after live key 3 (not the earlier live prefix key 0).
    fn app() -> Element {
        let items: &[(i32, bool)] = match generation() % 2 {
            0 => &[
                (0, true),
                (1, true),
                (2, false),
                (3, true),
                (4, false),
                (5, true),
                (6, true),
                (7, false),
            ],
            1 => &[
                (0, true),
                (6, true),
                (2, false),
                (5, true),
                (1, true),
                (3, true),
                (4, false),
                (8, true),
                (7, false),
            ],
            _ => unreachable!(),
        };

        rsx! {
            div {
                "before"
                for (k, live) in items.iter().copied() {
                    Fragment { key: "{k}",
                        if live {
                            span { id: "{k}", "{k}" }
                        }
                    }
                }
                "after"
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches_vdom(&dom);

    dom.mark_dirty(ScopeId::APP);
    let summary = oracle.render(&mut dom);
    oracle.assert_matches_vdom(&dom);
    assert_eq!(summary.loads, 1);
    assert_eq!(summary.removes, 0);
}

#[test]
fn keyed_reorder_all_stable_children_empty_uses_fallback() {
    // Stable LIS child (key 1) is DOM-empty, so the placed children (key 2, key 3) have neither a
    // live following stable sibling nor a live preceding stable sibling and must use fallback_site.
    fn app() -> Element {
        let items: &[(i32, bool)] = match generation() % 2 {
            0 => &[(1, false), (2, true)],
            1 => &[(2, true), (1, false), (3, true)],
            _ => unreachable!(),
        };

        rsx! {
            div {
                "before"
                for (k, live) in items.iter().copied() {
                    Fragment { key: "{k}",
                        if live {
                            span { id: "{k}", "{k}" }
                        }
                    }
                }
                "after"
            }
        }
    }

    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    oracle.assert_matches_vdom(&dom);

    dom.mark_dirty(ScopeId::APP);
    oracle.render(&mut dom);
    oracle.assert_matches_vdom(&dom);
}

fn rebuild(
    app: fn() -> Element,
    expected_order: &[i32],
) -> (VirtualDom, RendererOracle, Vec<(String, OracleNodeId)>) {
    let mut dom = VirtualDom::new(app);
    let mut oracle = RendererOracle::new();
    oracle.rebuild(&mut dom);
    assert_keyed_order(&oracle, expected_order);
    let identities = oracle.identities_by_attr("id");
    (dom, oracle, identities)
}

fn rerender(
    dom: &mut VirtualDom,
    oracle: &mut RendererOracle,
    expected_order: &[i32],
) -> (EditSummary, Vec<(String, OracleNodeId)>) {
    let previous = oracle.identities_by_attr("id");
    dom.mark_dirty(ScopeId::APP);
    let summary = oracle.render(dom);
    assert_keyed_order(oracle, expected_order);
    let current = oracle.identities_by_attr("id");
    assert_common_identities_preserved(&previous, &current);
    (summary, current)
}

fn assert_move_only(summary: EditSummary) {
    assert_eq!(summary.loads, 0);
    assert_eq!(summary.removes, 0);
    assert_eq!(summary.replaces, 0);
}

fn assert_keyed_order(oracle: &RendererOracle, expected: &[i32]) {
    assert_eq!(oracle.snapshot(), keyed_divs(expected));
}

fn keyed_divs(ids: &[i32]) -> Vec<SnapshotNode> {
    ids.iter().map(|id| keyed_div(*id)).collect()
}

fn keyed_div(id: i32) -> SnapshotNode {
    SnapshotNode::Element {
        tag: "div".to_string(),
        namespace: None,
        attrs: vec![SnapshotAttr {
            name: "id".to_string(),
            namespace: None,
            value: id.to_string(),
        }],
        listeners: Vec::new(),
        children: Vec::new(),
    }
}

fn assert_common_identities_preserved(
    previous: &[(String, OracleNodeId)],
    current: &[(String, OracleNodeId)],
) {
    for (value, previous_id) in previous {
        if let Some((_, current_id)) = current
            .iter()
            .find(|(current_value, _)| current_value == value)
        {
            assert_eq!(
                previous_id, current_id,
                "node identity for `id={value}` was not preserved"
            );
        }
    }
}
