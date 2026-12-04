//! The laid-out node rect in terminal cells: computed once per frame after
//! layout, read by interaction, scrolling, extraction, and apps.
//!
//! One node yields three rects because three different questions get asked
//! of it. `rect` is the outer box that borders and backgrounds paint into,
//! `content` is what text and children lay out inside, and `visible` is
//! `rect` narrowed by the inherited clip - the only one input arbitration
//! hit-tests, so a node scrolled out of its container stops being clickable
//! even though it still has a rect.

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Commands, Component, Query, Res};
use bevy_math::Vec2;
use bevy_ui::{
    CalculatedClip, CalculatedClipRect, ComputedNode, ComputedUiTargetCamera, UiGlobalTransform,
};
use plurimus_core::ratatui_core::layout::Rect;
use plurimus_core::{CellSize, ResolvedViewport};

/// The node's laid-out rects in terminal cells, cut to its camera's viewport.
/// Zero until the first layout pass, when no target camera resolves, or when
/// no cell of the node is in view. Unlike
/// [`ComputedWidgetArea`](plurimus_ui::ComputedWidgetArea), which the bridge
/// writes only on upstream's text field, to place its caret, every laid-out
/// node carries one.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ComputedNodeRect {
    /// The outer rect, border and padding included.
    pub rect: Rect,
    /// The content box: `rect` minus border and padding.
    pub content: Rect,
    /// `rect` intersected with the node's inherited clip; equals `rect`
    /// when nothing clips the node. What input arbitration hit-tests.
    pub visible: Rect,
}

/// A node's cell edges in screen space. Signed, unlike a [`Rect`], so a node
/// hanging off its viewport keeps its true edges for painting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellBox {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl CellBox {
    pub(crate) const fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// Columns from the left edge to the right, none for an inverted box.
    pub(crate) fn width(self) -> u16 {
        u16::try_from(self.right - self.left).unwrap_or(0)
    }

    /// The part of the box inside `area`, or [`Rect::ZERO`] when none is.
    pub(crate) fn clamped(self, area: Rect) -> Rect {
        let horizontal = |edge: i32| edge.clamp(area.left().into(), area.right().into()) as u16;
        let vertical = |edge: i32| edge.clamp(area.top().into(), area.bottom().into()) as u16;
        let (left, right) = (horizontal(self.left), horizontal(self.right));
        let (top, bottom) = (vertical(self.top), vertical(self.bottom));
        if right <= left || bottom <= top {
            return Rect::ZERO;
        }
        Rect::new(left, top, right - left, bottom - top)
    }
}

// Each edge rounds on its own, which keeps adjacent nodes gapless.
fn cell_box(min: Vec2, max: Vec2, viewport: Rect, cell: Vec2) -> CellBox {
    let edge = |position: f32, origin: u16| (position + f32::from(origin)).round() as i32;
    let (min, max) = (min / cell, max / cell);
    CellBox {
        left: edge(min.x, viewport.x),
        top: edge(min.y, viewport.y),
        right: edge(max.x, viewport.x),
        bottom: edge(max.y, viewport.y),
    }
}

/// The node's outer box and its content box. Painting and hit-testing both
/// derive from these, so the two agree on where every edge falls.
pub(crate) fn node_boxes(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    viewport: Rect,
    cell: Vec2,
) -> (CellBox, CellBox) {
    let half = computed.size / 2.0;
    let content_box = computed.content_box();
    (
        cell_box(
            transform.translation - half,
            transform.translation + half,
            viewport,
            cell,
        ),
        cell_box(
            transform.translation + content_box.min,
            transform.translation + content_box.max,
            viewport,
            cell,
        ),
    )
}

/// The node's rects in cells: its outer box, its content box, and the outer
/// box under `clip`, each cut to `viewport`. `None` when no cell of the node
/// is in view: it lies outside the viewport, or its box rounds to no cells.
///
/// `viewport` is the viewport, in cells, of the camera the node is laid out
/// through: its origin is added and the rects are cut to it. `cell` is a
/// cell's size in the pixels `computed` is laid out in. A host laying nodes
/// out through a window's camera passes the whole window, at the origin, and
/// its cell in physical pixels.
#[must_use]
pub fn node_cell_rects(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>,
    viewport: Rect,
    cell: Vec2,
) -> Option<ComputedNodeRect> {
    let (node, content) = node_boxes(computed, transform, viewport, cell);
    let rect = node.clamped(viewport);
    if rect.is_empty() {
        return None;
    }
    let content = content.clamped(viewport);
    let visible = clip.map_or(rect, |clip| {
        rect.intersection(clip_cells(clip, viewport, cell))
    });
    Some(ComputedNodeRect {
        rect,
        content,
        visible,
    })
}

/// The inherited clip in cells, every clipping ancestor intersected.
pub(crate) fn clip_cells(clip: &CalculatedClip, viewport: Rect, cell: Vec2) -> Rect {
    clip.rects().map_or(Rect::ZERO, |rects| {
        rects
            .iter()
            .map(|clip| clip_rect_cells(clip, viewport, cell))
            .fold(viewport, Rect::intersection)
    })
}

// An axis that does not clip is infinite, and 0 * inf in the transform would
// be NaN; past this bound an edge is off every screen anyway.
const CLIP_EDGE_BOUND: f32 = 1e9;

// Bounds the clip rect's corners in world space, so a rotated clip widens
// to its bounding box rather than vanishing.
fn clip_rect_cells(clip: &CalculatedClipRect, viewport: Rect, cell: Vec2) -> Rect {
    let bound = Vec2::splat(CLIP_EDGE_BOUND);
    let (min, max) = (clip.rect.min.max(-bound), clip.rect.max.min(bound));
    let to_world = clip.world_to_clip_local.inverse();
    let world = [min, max, Vec2::new(min.x, max.y), Vec2::new(max.x, min.y)]
        .into_iter()
        .fold(bevy_math::Rect::EMPTY, |bounds, corner| {
            bounds.union_point(to_world.transform_point2(corner))
        });
    cell_box(world.min, world.max, viewport, cell).clamped(viewport)
}

pub(crate) fn compute_node_rects(
    cameras: Query<&ResolvedViewport>,
    cell: Res<CellSize>,
    mut nodes: Query<(
        Entity,
        &ComputedNode,
        &UiGlobalTransform,
        &ComputedUiTargetCamera,
        Option<&CalculatedClip>,
        Option<&mut ComputedNodeRect>,
    )>,
    mut commands: Commands,
) {
    for (entity, computed, transform, camera, clip, rect) in &mut nodes {
        let resolved = camera
            .get()
            .and_then(|camera| cameras.get(camera).ok())
            .and_then(|viewport| node_cell_rects(computed, transform, clip, viewport.0, cell.vec()))
            .unwrap_or_default();
        match rect {
            Some(mut rect) => {
                rect.set_if_neq(resolved);
            }
            None => {
                commands.entity(entity).insert(resolved);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CellBox, clip_cells, node_cell_rects};
    use bevy_math::{Affine2, Vec2};
    use bevy_ui::{CalculatedClip, ComputedNode, UiGlobalTransform};
    use plurimus_core::ratatui_core::layout::Rect;

    const VIEWPORT: Rect = Rect::new(2, 1, 6, 4);

    fn node(min: Vec2, size: Vec2) -> (ComputedNode, UiGlobalTransform) {
        let computed = ComputedNode {
            size,
            ..ComputedNode::default()
        };
        (computed, Affine2::from_translation(min + size / 2.0).into())
    }

    fn outer(min: Vec2, size: Vec2, viewport: Rect, cell: Vec2) -> Option<Rect> {
        let (computed, transform) = node(min, size);
        node_cell_rects(&computed, &transform, None, viewport, cell).map(|rects| rects.rect)
    }

    #[test]
    fn a_node_is_offset_by_the_origin_of_the_viewport_it_is_laid_out_in() {
        let (min, size) = (Vec2::new(1.0, 1.0), Vec2::new(3.0, 2.0));

        assert_eq!(
            outer(min, size, VIEWPORT, Vec2::ONE),
            Some(Rect::new(3, 2, 3, 2))
        );
        let window = Rect::new(0, 0, 8, 5);
        assert_eq!(
            outer(min, size, window, Vec2::ONE),
            Some(Rect::new(1, 1, 3, 2))
        );
    }

    #[test]
    fn a_node_at_twice_the_pixels_lands_on_the_same_cells_at_twice_the_cell() {
        let (min, size) = (Vec2::new(12.0, 8.0), Vec2::new(20.0, 24.0));
        let cell = Vec2::new(4.0, 8.0);
        let window = Rect::new(0, 0, 20, 10);

        let plain = outer(min, size, window, cell);

        assert_eq!(plain, Some(Rect::new(3, 1, 5, 3)));
        assert_eq!(outer(min * 2.0, size * 2.0, window, cell * 2.0), plain);
    }

    #[test]
    fn a_node_wholly_outside_the_viewport_has_no_rects() {
        let beside = outer(
            Vec2::new(6.0, 0.0),
            Vec2::new(3.0, 1.0),
            VIEWPORT,
            Vec2::ONE,
        );

        assert_eq!(beside, None);
    }

    #[test]
    fn the_content_box_is_the_outer_box_less_border_and_the_visible_one_is_clipped() {
        let (mut computed, transform) = node(Vec2::ZERO, Vec2::new(6.0, 4.0));
        computed.border.min_inset = Vec2::ONE;
        computed.border.max_inset = Vec2::ONE;
        let mut clip = CalculatedClip::default();
        push_clip(&mut clip, Vec2::new(1.5, 2.0), Vec2::new(3.0, 4.0));

        let rects = node_cell_rects(&computed, &transform, Some(&clip), VIEWPORT, Vec2::ONE)
            .expect("the node is in view");

        assert_eq!(rects.rect, Rect::new(2, 1, 6, 4));
        assert_eq!(rects.content, Rect::new(3, 2, 4, 2));
        assert_eq!(rects.visible, Rect::new(2, 1, 3, 4));
    }

    #[test]
    fn a_box_is_cut_to_the_viewport_on_every_side() {
        let overflowing = CellBox {
            left: -3,
            top: -1,
            right: 20,
            bottom: 9,
        };

        assert_eq!(overflowing.clamped(VIEWPORT), VIEWPORT);
    }

    #[test]
    fn a_box_wholly_outside_the_viewport_is_nothing() {
        let beside = CellBox {
            left: 8,
            top: 1,
            right: 12,
            bottom: 3,
        };

        assert_eq!(beside.clamped(VIEWPORT), Rect::ZERO);
    }

    fn push_clip(clip: &mut CalculatedClip, center: Vec2, size: Vec2) {
        clip.push_rect(
            bevy_math::Rect::from_center_size(Vec2::ZERO, size),
            Affine2::from_translation(-center),
        );
    }

    #[test]
    fn no_clipping_ancestor_leaves_the_viewport() {
        assert_eq!(
            clip_cells(&CalculatedClip::default(), VIEWPORT, Vec2::ONE),
            VIEWPORT
        );
    }

    #[test]
    fn a_fully_clipped_node_has_no_visible_cells() {
        assert_eq!(
            clip_cells(&CalculatedClip::FullyClipped, VIEWPORT, Vec2::ONE),
            Rect::ZERO
        );
    }

    #[test]
    fn nested_clips_intersect_and_an_unclipped_axis_spans_the_viewport() {
        let mut clip = CalculatedClip::default();
        push_clip(
            &mut clip,
            Vec2::new(0.0, 2.5),
            Vec2::new(f32::INFINITY, 1.0),
        );
        assert_eq!(
            clip_cells(&clip, VIEWPORT, Vec2::ONE),
            Rect::new(2, 3, 6, 1)
        );

        push_clip(&mut clip, Vec2::new(3.0, 2.0), Vec2::new(4.0, 2.0));
        assert_eq!(
            clip_cells(&clip, VIEWPORT, Vec2::ONE),
            Rect::new(3, 3, 4, 1)
        );
    }
}
