//! `bevy_ui`'s [`UiStack`], filled here because the system that fills it
//! upstream is private to `bevy_ui`'s own plugin.
//!
//! The order is `plurimus_ui`'s, which stacks nodes and widgets together
//! the way upstream stacks nodes; this keeps the nodes of it for `bevy_ui`'s
//! own readers.

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{DetectChangesMut, Local, Query, ResMut, With};
use bevy_ui::{ComputedNode, ComputedStackIndex, ComputedUiTargetCamera, UiStack};
use plurimus_core::UiStackIndex;

type Nodes<'w, 's> = Query<
    'w,
    's,
    (
        &'static UiStackIndex,
        Entity,
        &'static ComputedUiTargetCamera,
    ),
    With<ComputedNode>,
>;

// A slice is a run of nodes on one camera, since upstream's picking reads
// the camera once per slice and nodes of different roots interleave here.
pub(crate) fn fill_ui_stack(
    mut stack: ResMut<UiStack>,
    nodes: Nodes,
    mut indices: Query<&mut ComputedStackIndex>,
    mut placed: Local<Vec<(u32, Entity, Option<Entity>)>>,
) {
    placed.clear();
    placed.extend(
        nodes
            .iter()
            .filter(|(index, ..)| index.0 != 0)
            .map(|(index, entity, camera)| (index.0, entity, camera.get())),
    );
    placed.sort_unstable_by_key(|&(index, ..)| index);
    let UiStack { partition, uinodes } = &mut *stack;
    partition.clear();
    uinodes.clear();
    for slice in placed.chunk_by(|(.., before), (.., after)| before == after) {
        let start = uinodes.len();
        uinodes.extend(slice.iter().map(|&(_, entity, _)| entity));
        partition.push(start..uinodes.len());
    }
    for (index, &entity) in stack.uinodes.iter().enumerate() {
        if let Ok(mut stack_index) = indices.get_mut(entity) {
            stack_index.set_if_neq(ComputedStackIndex(index as u32));
        }
    }
}
