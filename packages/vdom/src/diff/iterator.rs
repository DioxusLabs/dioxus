//! Fragment child reconciliation.
//!
//! Invariants maintained here:
//! - Non-empty fragment diffs always write one mount per new child into the fragment child writer
//!   range.

use crate::{
    DynamicNode, ElementId, VNodeChild, VirtualDom,
    diff::{
        context::{DiffFrame, DiffState},
        placement::InsertionSite,
    },
    innerlude::{MountId, WriteMutations},
    mount::FragmentMountWriter,
    nodes::VNode,
};

use rustc_hash::FxHashMap;
use std::ops::Range;

struct FragmentPlacementPlan {
    new_to_old: Vec<Option<usize>>,
    stable: Vec<bool>,
}

impl FragmentPlacementPlan {
    fn new(len: usize) -> Self {
        Self {
            new_to_old: vec![None; len],
            stable: vec![false; len],
        }
    }

    fn reuse(&mut self, new_index: usize, old_index: usize, old: &VNode, new: &VNode) {
        self.new_to_old[new_index] = Some(old_index);
        self.stable[new_index] = old.template() == new.template();
    }
}

fn all_same_template(old: &[VNode], new: &[VNode]) -> bool {
    dioxus_debug_assert!(old.len() == new.len());
    old.iter()
        .zip(new)
        .all(|(o, n)| o.template() == n.template())
}

/// The shared inputs threaded through fragment placement: the old/new sibling slices, their
/// mounts, the parent mount, and where resulting child mounts are written.
#[derive(Clone, Copy)]
struct FragmentInputs<'a> {
    old: &'a [VNode],
    old_mounts: &'a [MountId],
    new: &'a [VNode],
    parent: Option<MountId>,
    new_children: FragmentMountWriter,
}

impl DiffState<'_, '_, '_, '_> {
    /// Diff paired children whose templates match, leaving their mounts in place and homing each
    /// mount at its new fragment slot only after its own diff finishes so in-flight placement
    /// keeps reading its old committed index.
    fn diff_stable_slice(
        &mut self,
        old: &[VNode],
        old_mounts: &[MountId],
        new: &[VNode],
        new_children: FragmentMountWriter,
        new_offset: usize,
    ) {
        dioxus_debug_assert!(old.len() == old_mounts.len());
        dioxus_debug_assert!(old.len() == new.len());
        for idx in 0..new.len() {
            let old_mount = old_mounts[idx];
            let mount = DiffFrame::new(old_mount, &old[idx], &new[idx]).diff_into(self);
            dioxus_debug_assert!(mount == old_mount, "same-template diff must keep its mount");
            self.dom
                .set_mounted_fragment_child(new_children, new_offset + idx, mount);
        }
    }

    /// Diff two non-empty fragment child lists.
    ///
    /// Invariant: both lists are internally homogeneous with respect to keys: either every child is
    /// keyed or no child is keyed.
    pub(crate) fn diff_non_empty_fragment(
        &mut self,
        old: &[VNode],
        old_mounts: &[MountId],
        new: &[VNode],
        parent: Option<MountId>,
        new_children: FragmentMountWriter,
        fallback_site: Option<InsertionSite>,
    ) {
        dioxus_debug_assert!(
            new_children.len() == new.len(),
            "fragment child writer range must match the new child list"
        );
        let new_is_keyed = new[0].key().is_some();
        let old_is_keyed = old[0].key().is_some();
        dioxus_debug_assert!(
            new.iter().all(|n| n.key().is_some() == new_is_keyed),
            "all siblings must be keyed or all siblings must be non-keyed"
        );
        dioxus_debug_assert!(
            old.iter().all(|o| o.key().is_some() == old_is_keyed),
            "all siblings must be keyed or all siblings must be non-keyed"
        );

        if new_is_keyed && old_is_keyed {
            self.diff_keyed_children(old, old_mounts, new, parent, new_children, fallback_site)
        } else {
            self.diff_non_keyed_children(old, old_mounts, new, parent, new_children, fallback_site)
        }
    }

    /// Diff children that are not keyed.
    ///
    /// Invariant: pair indices preserve child identity.
    fn diff_non_keyed_children(
        &mut self,
        old: &[VNode],
        old_mounts: &[MountId],
        new: &[VNode],
        parent: Option<MountId>,
        new_children: FragmentMountWriter,
        fallback_site: Option<InsertionSite>,
    ) {
        // Handled these cases in `diff_children` before calling this function.
        dioxus_debug_assert!(!new.is_empty());
        dioxus_debug_assert!(!old.is_empty());

        let paired = old.len().min(new.len());
        if all_same_template(&old[..paired], &new[..paired]) {
            self.diff_stable_slice(
                &old[..paired],
                &old_mounts[..paired],
                &new[..paired],
                new_children,
                0,
            );

            if new.len() > old.len() {
                self.create_children_at_site_with_mounts(
                    &new[paired..],
                    parent,
                    |state| {
                        (0..paired)
                            .rev()
                            .find_map(|idx| {
                                new[idx]
                                    .find_last_element(old_mounts[idx], state.dom)
                                    .map(InsertionSite::after)
                            })
                            .or(fallback_site)
                            .expect("visible fragment placement requires a fallback insertion site")
                    },
                    |dom, offset, mount| {
                        dom.set_mounted_fragment_child(new_children, paired + offset, mount);
                    },
                );
            } else if old.len() > new.len() {
                self.dom.remove_nodes(
                    self.to.as_deref_mut(),
                    &old[new.len()..],
                    &old_mounts[new.len()..],
                );
            }
            return;
        }

        let mut plan = FragmentPlacementPlan::new(new.len());

        for idx in 0..paired {
            plan.reuse(idx, idx, &old[idx], &new[idx]);
        }

        self.execute_fragment_plan(
            FragmentInputs {
                old,
                old_mounts,
                new,
                parent,
                new_children,
            },
            plan,
            fallback_site,
        );

        if old.len() > new.len() {
            self.dom.remove_nodes(
                self.to.as_deref_mut(),
                &old[new.len()..],
                &old_mounts[new.len()..],
            );
        }
    }

    /// Diff keyed children.
    ///
    /// Invariant: keys are unique within each sibling list.
    fn diff_keyed_children(
        &mut self,
        old: &[VNode],
        old_mounts: &[MountId],
        new: &[VNode],
        parent: Option<MountId>,
        new_children: FragmentMountWriter,
        fallback_site: Option<InsertionSite>,
    ) {
        #[cfg(debug_assertions)]
        {
            let assert_unique_keys = |children: &[VNode]| {
                let mut keys = rustc_hash::FxHashSet::default();
                for child in children {
                    let key = child.key();
                    dioxus_debug_assert!(
                        key.is_some(),
                        "if any sibling is keyed, all siblings must be keyed"
                    );
                    keys.insert(key);
                }
                dioxus_debug_assert!(
                    children.len() == keys.len(),
                    "keyed siblings must each have a unique key"
                );
            };
            assert_unique_keys(old);
            assert_unique_keys(new);
        }

        // Peel the shared prefix and suffix so the key map and LIS only cover the
        // middle that actually reordered. Edits confined to the ends - append,
        // prepend, truncation, in-place updates, or a localized reorder inside a
        // large stable list - never build a full-length key map.
        let min_len = old.len().min(new.len());
        let mut prefix = 0;
        while prefix < min_len && old[prefix].key() == new[prefix].key() {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < min_len - prefix
            && old[old.len() - 1 - suffix].key() == new[new.len() - 1 - suffix].key()
        {
            suffix += 1;
        }

        let old_suffix_start = old.len() - suffix;
        let new_suffix_start = new.len() - suffix;

        // When no middle keys reordered (pure in-place update, pure insertion, or pure removal)
        // and all matched children kept their template, reconcile directly with zero scratch
        // allocations and only resolve a single boundary anchor if new children are inserted.
        if (prefix == old_suffix_start || prefix == new_suffix_start)
            && all_same_template(&old[..prefix], &new[..prefix])
            && all_same_template(&old[old_suffix_start..], &new[new_suffix_start..])
        {
            self.diff_stable_slice(
                &old[..prefix],
                &old_mounts[..prefix],
                &new[..prefix],
                new_children,
                0,
            );
            self.diff_stable_slice(
                &old[old_suffix_start..],
                &old_mounts[old_suffix_start..],
                &new[new_suffix_start..],
                new_children,
                new_suffix_start,
            );

            if prefix < new_suffix_start {
                self.create_children_at_site_with_mounts(
                    &new[prefix..new_suffix_start],
                    parent,
                    |state| {
                        (0..suffix)
                            .find_map(|offset| {
                                new[new_suffix_start + offset]
                                    .find_first_element(
                                        old_mounts[old_suffix_start + offset],
                                        state.dom,
                                    )
                                    .map(InsertionSite::before)
                            })
                            .or_else(|| {
                                (0..prefix).rev().find_map(|idx| {
                                    new[idx]
                                        .find_last_element(old_mounts[idx], state.dom)
                                        .map(InsertionSite::after)
                                })
                            })
                            .or(fallback_site)
                            .expect("visible fragment placement requires a fallback insertion site")
                    },
                    |dom, offset, mount| {
                        dom.set_mounted_fragment_child(new_children, prefix + offset, mount);
                    },
                );
            } else if prefix < old_suffix_start {
                for (child_to_remove, mount_to_remove) in old[prefix..old_suffix_start]
                    .iter()
                    .zip(&old_mounts[prefix..old_suffix_start])
                {
                    child_to_remove.remove_node(*mount_to_remove, self.dom, self.to.as_deref_mut());
                }
            }
            return;
        }

        let mut plan = FragmentPlacementPlan::new(new.len());

        for idx in 0..prefix {
            plan.reuse(idx, idx, &old[idx], &new[idx]);
        }

        for offset in 0..suffix {
            let old_idx = old_suffix_start + offset;
            let new_idx = new_suffix_start + offset;
            plan.reuse(new_idx, old_idx, &old[old_idx], &new[new_idx]);
        }

        let mut old_mid_is_shared = Vec::new();
        if prefix < old_suffix_start && prefix < new_suffix_start {
            old_mid_is_shared.resize(old_suffix_start - prefix, false);
            let old_key_to_old_index = old[prefix..old_suffix_start]
                .iter()
                .enumerate()
                .map(|(i, o)| (o.key().unwrap(), prefix + i))
                .collect::<FxHashMap<_, _>>();

            let mut shared = Vec::new();
            for (middle_new_idx, node) in new[prefix..new_suffix_start].iter().enumerate() {
                let Some(&old_index) = old_key_to_old_index.get(node.key().unwrap()) else {
                    continue;
                };
                let middle_old_idx = old_index - prefix;
                if old_mid_is_shared[middle_old_idx] {
                    continue;
                }
                old_mid_is_shared[middle_old_idx] = true;
                let new_idx = prefix + middle_new_idx;
                plan.new_to_old[new_idx] = Some(old_index);
                shared.push((new_idx, old_index));
            }

            if !shared.is_empty() {
                let mut lis_sequence = Vec::with_capacity(shared.len());
                let mut allocation = vec![0; shared.len() * 2];
                let (predecessors, starts) = allocation.split_at_mut(shared.len());

                longest_increasing_subsequence::lis_with(
                    &shared,
                    &mut lis_sequence,
                    |a, b| a.1 < b.1,
                    predecessors,
                    starts,
                );

                for idx in lis_sequence {
                    let (new_idx, old_idx) = shared[idx];
                    plan.stable[new_idx] = old[old_idx].template() == new[new_idx].template();
                }
            }
        }

        self.execute_fragment_plan(
            FragmentInputs {
                old,
                old_mounts,
                new,
                parent,
                new_children,
            },
            plan,
            fallback_site,
        );

        if prefix < old_suffix_start {
            for (mid_idx, (child_to_remove, mount_to_remove)) in old[prefix..old_suffix_start]
                .iter()
                .zip(&old_mounts[prefix..old_suffix_start])
                .enumerate()
            {
                if old_mid_is_shared.get(mid_idx).copied().unwrap_or(false) {
                    continue;
                }
                child_to_remove.remove_node(*mount_to_remove, self.dom, self.to.as_deref_mut());
            }
        }
    }

    fn execute_fragment_plan(
        &mut self,
        inputs: FragmentInputs,
        plan: FragmentPlacementPlan,
        fallback_site: Option<InsertionSite>,
    ) {
        let FragmentInputs {
            old,
            old_mounts,
            new,
            new_children,
            ..
        } = inputs;

        let mut first_unstable = None;
        let mut last_unstable = 0;

        for (idx, new_node) in new.iter().enumerate() {
            if !plan.stable[idx] {
                first_unstable.get_or_insert(idx);
                last_unstable = idx;
                continue;
            }
            let old_index = plan.new_to_old[idx].expect("stable child must be reused");
            let old_mount = old_mounts[old_index];
            let mount = DiffFrame::new(old_mount, &old[old_index], new_node).diff_into(self);
            dioxus_debug_assert!(mount == old_mount, "same-template diff must keep its mount");
            self.dom
                .set_mounted_fragment_child(new_children, idx, mount);
        }

        // Only resolve placement runs and stable edges when at least one child is `!stable`,
        // scanning stable children lazily at run boundaries instead of eagerly walking every
        // stable sibling in the list.
        let Some(mut idx) = first_unstable else {
            return;
        };

        while idx <= last_unstable {
            let run_start = idx;
            let mut cursor = run_start + 1;
            let mut next_first = None;

            while cursor < new.len() {
                if plan.stable[cursor] {
                    let old_index = plan.new_to_old[cursor].expect("stable child must be reused");
                    if let Some(id) =
                        new[cursor].find_first_element(old_mounts[old_index], self.dom)
                    {
                        next_first = Some(id);
                        break;
                    }
                }
                cursor += 1;
            }

            let site = if self.to.is_some() {
                Some(
                    next_first
                        .map(InsertionSite::before)
                        .or_else(|| {
                            (0..run_start).rev().find_map(|prev_idx| {
                                if !plan.stable[prev_idx] {
                                    return None;
                                }
                                let old_index =
                                    plan.new_to_old[prev_idx].expect("stable child must be reused");
                                new[prev_idx]
                                    .find_last_element(old_mounts[old_index], self.dom)
                                    .map(InsertionSite::after)
                            })
                        })
                        .or(fallback_site)
                        .expect("visible fragment placement requires a fallback insertion site"),
                )
            } else {
                None
            };

            self.execute_placement_run(&inputs, &plan, run_start..cursor, site);

            idx = cursor + 1;
            while idx <= last_unstable && plan.stable[idx] {
                idx += 1;
            }
        }
    }

    fn execute_placement_run(
        &mut self,
        inputs: &FragmentInputs,
        plan: &FragmentPlacementPlan,
        range: Range<usize>,
        site: Option<InsertionSite>,
    ) {
        let context = self.context();
        let runtime = self.dom.runtime.clone();
        let dom = &mut *self.dom;
        let mut replaced_nodes = Vec::new();
        if let Some(to) = self.to.as_deref_mut() {
            let site = site.expect("visible fragment placement requires a resolved insertion site");
            site.create_and_place_with_result(to, runtime, |to| {
                let mut state = DiffState::new_with_context(dom, Some(to), context);
                let nodes =
                    state.create_or_diff_placed_range(inputs, plan, range, &mut replaced_nodes);
                (nodes, nodes)
            });
        } else {
            let mut state = DiffState::new_with_context(dom, None, context);
            state.create_or_diff_placed_range(inputs, plan, range, &mut replaced_nodes);
        }

        for (node, mount) in replaced_nodes.into_iter().rev() {
            node.remove_node(mount, self.dom, self.to.as_deref_mut());
        }
    }

    /// Materialize every non-stable child in a fragment placement range at the current renderer
    /// insertion site. Stable children inside the range are DOM-empty anchors in the logical order,
    /// so they are skipped while neighbouring placed children are spliced as one host segment.
    fn create_or_diff_placed_range<'a>(
        &mut self,
        inputs: &FragmentInputs<'a>,
        plan: &FragmentPlacementPlan,
        range: Range<usize>,
        replaced_nodes: &mut Vec<(&'a VNode, MountId)>,
    ) -> usize {
        let FragmentInputs {
            old,
            old_mounts,
            new,
            parent,
            new_children,
        } = *inputs;

        let mut nodes = 0;
        for new_index in range {
            if plan.stable[new_index] {
                continue;
            }
            let new_node = &new[new_index];
            let (created_nodes, mount) = if let Some(old_index) = plan.new_to_old[new_index] {
                let old_mount = old_mounts[old_index];
                let old_node = &old[old_index];
                if old_node.template() != new_node.template() {
                    let created = new_node.create_mounted(self.dom, parent, self.to.as_deref_mut());
                    replaced_nodes.push((old_node, old_mount));
                    (created.nodes, created.mount)
                } else {
                    let mount = DiffFrame::new(old_mount, old_node, new_node).diff_into(self);
                    let nodes = if let Some(to) = self.to.as_deref_mut() {
                        crate::MountedVNode::new(new_node, mount).push_all_root_nodes(self.dom, to)
                    } else {
                        0
                    };
                    (nodes, mount)
                }
            } else {
                let created = new_node.create_mounted(self.dom, parent, self.to.as_deref_mut());
                (created.nodes, created.mount)
            };
            self.dom
                .set_mounted_fragment_child(new_children, new_index, mount);
            nodes += created_nodes;
        }
        nodes
    }

    /// Create `new` under `parent`. When a writer is active the children are placed at `site`
    /// (computed lazily - no-writer diffs only materialize mount state and resolve no placement);
    /// otherwise only their mount state is created.
    pub(super) fn create_children_at_site(
        &mut self,
        new: &[VNode],
        parent: Option<MountId>,
        site: impl FnOnce(&mut Self) -> InsertionSite,
        children: FragmentMountWriter,
    ) -> usize {
        self.create_children_at_site_with_mounts(new, parent, site, |dom, idx, mount| {
            dom.set_mounted_fragment_child(children, idx, mount)
        })
    }

    fn create_children_at_site_with_mounts(
        &mut self,
        new: &[VNode],
        parent: Option<MountId>,
        site: impl FnOnce(&mut Self) -> InsertionSite,
        mut created_mount: impl FnMut(&mut VirtualDom, usize, MountId),
    ) -> usize {
        if self.has_writer() {
            let site = site(self);
            let to = self.to.as_deref_mut().expect("writer checked");
            site.create_and_place_with_result(to, self.dom.runtime.clone(), |to| {
                let nodes = self.dom.create_children_with_mounts(
                    Some(to),
                    new,
                    parent,
                    |dom, idx, mount| {
                        created_mount(dom, idx, mount);
                    },
                );
                (nodes, nodes)
            })
        } else {
            self.dom
                .create_children_with_mounts(self.to.as_deref_mut(), new, parent, created_mount)
        }
    }
}

impl crate::MountedVNode<'_> {
    /// Push all the root nodes on the stack
    pub(crate) fn push_all_root_nodes(
        self,
        dom: &VirtualDom,
        to: &mut dyn WriteMutations,
    ) -> usize {
        let mount = self.mount();
        let target_id = dom.current_render_target_id();

        let mut count = 0;
        for child in self.vnode().children() {
            match child {
                VNodeChild::Dynamic(anchor) => {
                    for slot in anchor.nodes() {
                        count +=
                            self.push_dynamic_root_node(slot.index(), mount, target_id, dom, to);
                    }
                }
                VNodeChild::Element(element) => {
                    if dom.mount_target_id(mount) == target_id
                        && let Some(anchor_idx) = element.anchor_index()
                        && let Some(id) = dom.mounted_anchor_node(mount, anchor_idx)
                    {
                        count += push_live_root(to, id.element_id());
                    }
                }
                VNodeChild::Text(text) => {
                    if dom.mount_target_id(mount) == target_id
                        && let Some(anchor_idx) = text.anchor_index()
                        && let Some(id) = dom.mounted_anchor_node(mount, anchor_idx)
                    {
                        count += push_live_root(to, id.element_id());
                    }
                }
            }
        }

        count
    }

    fn push_dynamic_root_node(
        self,
        idx: usize,
        mount: MountId,
        target_id: crate::RenderTargetId,
        dom: &VirtualDom,
        to: &mut dyn WriteMutations,
    ) -> usize {
        match &self.vnode().dynamic_node_values()[idx] {
            DynamicNode::Fragment(nodes) => {
                let mounts = dom.mounted_fragment_children_exact(mount, idx, nodes.len());
                nodes
                    .iter()
                    .zip(mounts)
                    .map(|(node, mount)| {
                        crate::MountedVNode::new(node, mount).push_all_root_nodes(dom, to)
                    })
                    .sum()
            }
            DynamicNode::Component(_) => dom
                .get_scope(dom.unchecked_mounted_dynamic_component_scope(mount, idx))
                .unwrap()
                .try_mounted_root_node()
                .expect("scope output")
                .push_all_root_nodes(dom, to),
            DynamicNode::Text(_) => {
                if dom.mount_target_id(mount) == target_id {
                    let id = dom
                        .unchecked_mounted_dynamic_text_node(mount, idx)
                        .element_id();
                    push_live_root(to, id)
                } else {
                    0
                }
            }
        }
    }
}

fn push_live_root(to: &mut dyn WriteMutations, id: ElementId) -> usize {
    // Callers (`push_all_root_nodes`) only reach this with `id` values just
    // read from a root anchor/dynamic text slot for a vnode whose mount target already matches
    // `target_id`, so the live element id has been allocated in that target by
    // `load_template_root` / `assign_node_id`.
    to.push_id(id);
    1
}
