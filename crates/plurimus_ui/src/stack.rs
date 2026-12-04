//! The one draw and pick order, built from the entity tree the way `bevy_ui`
//! stacks a window.
//!
//! Every entity carrying a [`UiStackIndex`] takes part - a widget, a
//! widget's area, or a `bevy_ui` node, each of which requires one - with each
//! ancestor above it. A node is whatever carries a [`ComputedNode`], which
//! upstream's scrollbar thumb does without a `Node`. A root is an entity with
//! no parent, or one carrying a [`GlobalZIndex`]; roots sort by global z,
//! then [`ZIndex`], then spawn order. Each root's subtree follows it depth first, children by `ZIndex`
//! and then child order, so a child stands over its parent and a later
//! sibling over an earlier one. An ancestor that is neither node nor widget
//! is still a level its children stack inside.

use bevy_ecs::entity::{Entity, EntityHashSet};
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{DetectChangesMut, Has, Local, Query, With};
use bevy_ecs::system::SystemParam;
use bevy_ui::{ComputedNode, GlobalZIndex, ZIndex};
use plurimus_core::{UiStackIndex, UiWidget};

use crate::interaction::ComputedWidgetArea;

// An `Entity` orders by its bits, with a later index first; the index
// itself orders roots the way they were spawned.
type StackRoot = (i32, i32, u32, Entity);

type Level = (Option<&'static GlobalZIndex>, Option<&'static ZIndex>);

#[derive(SystemParam)]
pub(crate) struct Tree<'w, 's> {
    stacked: Query<'w, 's, Entity, With<UiStackIndex>>,
    parents: Query<'w, 's, &'static ChildOf>,
    children: Query<'w, 's, &'static Children>,
    levels: Query<'w, 's, Level>,
    kinds: Query<'w, 's, (Has<ComputedNode>, Has<UiWidget>, Has<ComputedWidgetArea>)>,
}

#[derive(Default)]
pub(crate) struct Buffers {
    members: EntityHashSet,
    roots: Vec<StackRoot>,
    siblings: Vec<(i32, Entity)>,
}

/// Writes every stacked widget's and node's [`UiStackIndex`], counted from
/// one. An entity that is both takes two positions and holds the widget's,
/// so its node stays beneath its own widget.
pub(crate) fn compute_stack(
    tree: Tree,
    mut indices: Query<&mut UiStackIndex>,
    mut buffers: Local<Buffers>,
) {
    let Buffers {
        members,
        roots,
        siblings,
    } = &mut *buffers;
    collect_members(&tree, members);
    roots.clear();
    roots.extend(members.iter().filter_map(|&entity| {
        let (global_z, local_z) = tree.levels.get(entity).ok()?;
        (global_z.is_some() || !tree.parents.contains(entity)).then(|| {
            (
                global_z.map_or(0, |z| z.0),
                local_z.map_or(0, |z| z.0),
                entity.index_u32(),
                entity,
            )
        })
    }));
    roots.sort_unstable();
    let mut next = 0;
    for &(.., root) in roots.iter() {
        place_subtree(root, &tree, members, siblings, &mut |entity| {
            let Ok((is_node, draws, has_area)) = tree.kinds.get(entity) else {
                return;
            };
            next += u32::from(is_node) + u32::from(draws || has_area);
            if let Ok(mut index) = indices.get_mut(entity) {
                index.set_if_neq(UiStackIndex(next));
            }
        });
    }
}

// Every stacked entity and every ancestor of one; a walk up stops at the
// first entity an earlier walk already took.
fn collect_members(tree: &Tree, members: &mut EntityHashSet) {
    members.clear();
    for entity in &tree.stacked {
        if !members.insert(entity) {
            continue;
        }
        for ancestor in tree.parents.iter_ancestors(entity) {
            if !members.insert(ancestor) {
                break;
            }
        }
    }
}

// One sibling buffer serves every level: each call sorts the slice it
// appended and truncates it away on the way out.
fn place_subtree(
    entity: Entity,
    tree: &Tree,
    members: &EntityHashSet,
    siblings: &mut Vec<(i32, Entity)>,
    place: &mut impl FnMut(Entity),
) {
    place(entity);
    let start = siblings.len();
    if let Ok(children) = tree.children.get(entity) {
        siblings.extend(children.iter().filter_map(|&child| {
            let (global_z, local_z) = tree.levels.get(child).ok()?;
            (members.contains(&child) && global_z.is_none())
                .then(|| (local_z.map_or(0, |z| z.0), child))
        }));
    }
    siblings[start..].sort_by_key(|&(z, _)| z);
    for index in start..siblings.len() {
        place_subtree(siblings[index].1, tree, members, siblings, place);
    }
    siblings.truncate(start);
}
