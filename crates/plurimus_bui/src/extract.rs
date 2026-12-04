//! Turning laid-out `bevy_ui` nodes into paint-ready cell commands.
//!
//! Every [`ComputedNode`] that paints becomes a cell rect with its colors, gradients, shadows, corner glyphs and clip
//! already resolved, so the rasterizer only has to paint what it is handed.
//! Paint order is the one stack nodes share with widgets, read from
//! [`UiStack`] back to front: each run of nodes no widget stands between
//! becomes one [`ExtractedWidget`] at its place in that order, so a node
//! draws over the widgets beneath it in the stack and under those above.

use std::sync::Arc;

use bevy_camera::visibility::InheritedVisibility;
use bevy_color::ColorToPacked;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Commands;
use bevy_ecs::world::World;
use bevy_math::Vec2;
use bevy_ui::{
    BackgroundColor, BackgroundGradient, BorderColor, BorderGradient, BoxShadow, CalculatedClip,
    ComputedNode, ComputedUiTargetCamera, Gradient, Outline, UiGlobalTransform, UiStack,
};
use plurimus_core::ratatui_core::layout::Rect;
use plurimus_core::ratatui_core::style::Color as CellColor;
use plurimus_core::{
    CellSize, Extract, ExtractedWidget, ResolvedViewport, UiArea, UiStackIndex, UiWidget,
};
use plurimus_ui::TextRow;

use super::decorate::{
    Decoration, ValBasis, offset_and_inflate, resolve_gradients, resolve_shadows, rounded_corners,
};
use super::field::FieldRow;
use super::rasterize::NodeRun;
use super::rect::{CellBox, clip_cells, node_boxes};
use super::text::ResolvedText;

pub(crate) struct ExtractedBuiNode {
    pub(crate) rect: CellBox,
    pub(crate) clip: Option<Rect>,
    pub(crate) background: Option<CellColor>,
    pub(crate) border: Option<BorderSides>,
    pub(crate) outline: Option<OutlineRing>,
    pub(crate) text: Option<TextRun>,
    pub(crate) field: Option<FieldRun>,
    pub(crate) decoration: Decoration,
}

impl ExtractedBuiNode {
    // A node that only lays out its children would otherwise be extracted,
    // sorted and walked every frame to write no cell.
    const fn paints(&self) -> bool {
        self.background.is_some()
            || self.border.is_some()
            || self.outline.is_some()
            || self.text.is_some()
            || self.field.is_some()
            || !self.decoration.background_gradients.is_empty()
            || !self.decoration.shadows.is_empty()
    }
}

pub(crate) struct BorderSides {
    pub(crate) top: Option<CellColor>,
    pub(crate) right: Option<CellColor>,
    pub(crate) bottom: Option<CellColor>,
    pub(crate) left: Option<CellColor>,
}

/// One cell of border glyphs around the node, where `Outline` draws a ring
/// of any width outside the border box.
pub(crate) struct OutlineRing {
    pub(crate) rect: CellBox,
    pub(crate) color: CellColor,
}

/// A text field's row, drawn at the top of its node's content box.
pub(crate) struct FieldRun {
    pub(crate) row: TextRow,
    pub(crate) content: CellBox,
}

pub(crate) struct TextRun {
    pub(crate) text: ResolvedText,
    pub(crate) content: CellBox,
}

pub(crate) fn extract_bui_nodes(world: Extract<&World>, mut commands: Commands) {
    let world: &World = &world;
    let cell = world.resource::<CellSize>().vec();
    let stack = world.resource::<UiStack>();
    // A slice is one camera's; a gap in positions inside it is a widget
    // standing between two nodes.
    let runs = stack.partition.iter().flat_map(|slice| {
        stack.uinodes[slice.clone()].chunk_by(|&before, &after| {
            node_position(world, before) + 1 == node_position(world, after)
        })
    });
    for run in runs {
        let nodes: Vec<_> = run
            .iter()
            .filter_map(|&entity| convert(world, entity, cell))
            .collect();
        let camera = world
            .get::<ComputedUiTargetCamera>(run[0])
            .and_then(ComputedUiTargetCamera::get);
        if nodes.is_empty() || camera.is_none() {
            continue;
        }
        commands.spawn(
            ExtractedWidget::new(Arc::new(NodeRun { nodes, cell }), UiArea::Fill, run[0])
                .with_order(node_position(world, run[0]))
                .with_target(camera),
        );
    }
}

// An entity that is a widget too holds its widget's position, one above
// its node's.
fn node_position(world: &World, entity: Entity) -> u32 {
    let index = world.get::<UiStackIndex>(entity).map_or(0, |index| index.0);
    index.saturating_sub(u32::from(world.get::<UiWidget>(entity).is_some()))
}

fn convert(world: &World, entity: Entity, cell: Vec2) -> Option<ExtractedBuiNode> {
    if !world
        .get::<InheritedVisibility>(entity)
        .is_some_and(|visibility| visibility.get())
    {
        return None;
    }
    let computed = world.get::<ComputedNode>(entity)?;
    let camera = world.get::<ComputedUiTargetCamera>(entity)?.get()?;
    let viewport = world.get::<ResolvedViewport>(camera)?.0;
    let transform = world.get::<UiGlobalTransform>(entity)?;
    let (rect, content) = node_boxes(computed, transform, viewport, cell);
    if rect.is_empty() {
        return None;
    }
    let clip = world
        .get::<CalculatedClip>(entity)
        .map(|clip| clip_cells(clip, viewport, cell));
    let on_screen = rect.clamped(viewport);
    let on_screen = clip.map_or(on_screen, |clip| on_screen.intersection(clip));
    // Only a shadow can reach the screen from a node that is not on it.
    if on_screen.is_empty() && !world.entity(entity).contains::<BoxShadow>() {
        return None;
    }
    let frame = NodeFrame {
        rect,
        viewport,
        cell,
    };
    let decoration = node_decoration(world, entity, computed, frame);
    let (background, border) = solid_colors(
        world,
        entity,
        computed,
        !decoration.border_gradients.is_empty(),
    );
    let node = ExtractedBuiNode {
        rect,
        clip,
        background,
        border,
        outline: outline_ring(world, entity, computed, frame),
        text: text_run(world, entity, content),
        field: world
            .get::<FieldRow>(entity)
            .and_then(|drawn| drawn.0.clone())
            .map(|row| FieldRun { row, content }),
        decoration,
    };
    node.paints().then_some(node)
}

fn outline_ring(
    world: &World,
    entity: Entity,
    computed: &ComputedNode,
    frame: NodeFrame,
) -> Option<OutlineRing> {
    if computed.outline_width() <= 0.0 {
        return None;
    }
    let color = cell_color(world.get::<Outline>(entity)?.color)?;
    let gap = Vec2::splat(computed.outline_offset()) / frame.cell + Vec2::ONE;
    let rect = offset_and_inflate(frame.rect, Vec2::ZERO, gap)?;
    Some(OutlineRing { rect, color })
}

fn solid_colors(
    world: &World,
    entity: Entity,
    computed: &ComputedNode,
    has_border_gradient: bool,
) -> (Option<CellColor>, Option<BorderSides>) {
    let background = world
        .get::<BackgroundColor>(entity)
        .and_then(|background| cell_color(background.0));
    let border = border_sides(
        computed,
        world.get::<BorderColor>(entity),
        has_border_gradient,
    );
    (background, border)
}

#[derive(Clone, Copy)]
struct NodeFrame {
    rect: CellBox,
    viewport: Rect,
    cell: Vec2,
}

fn node_decoration(
    world: &World,
    entity: Entity,
    computed: &ComputedNode,
    frame: NodeFrame,
) -> Decoration {
    let size = computed.size;
    let basis = ValBasis {
        target: Vec2::new(
            f32::from(frame.viewport.width),
            f32::from(frame.viewport.height),
        ) * frame.cell,
        em: computed.em_size,
        rem: computed.rem_size,
    };
    let gradients = |list: Option<&Vec<Gradient>>| {
        list.map(|list| resolve_gradients(list, size, basis))
            .unwrap_or_default()
    };
    Decoration {
        corners: rounded_corners(computed.border_radius, frame.cell),
        background_gradients: gradients(world.get::<BackgroundGradient>(entity).map(|g| &g.0)),
        border_gradients: gradients(world.get::<BorderGradient>(entity).map(|g| &g.0)),
        shadows: world
            .get::<BoxShadow>(entity)
            .map(|shadow| resolve_shadows(shadow, frame.rect, size, basis, frame.cell))
            .unwrap_or_default(),
    }
}

pub(crate) fn cell_color(color: bevy_color::Color) -> Option<CellColor> {
    let srgba = color.to_srgba();
    if srgba.alpha <= f32::EPSILON {
        return None;
    }
    let [red, green, blue] = srgba.to_u8_array_no_alpha();
    Some(CellColor::Rgb(red, green, blue))
}

// A border gradient colors any side with border width, even without a
// solid BorderColor; the Reset placeholder is overpainted per cell.
fn border_sides(
    computed: &ComputedNode,
    colors: Option<&BorderColor>,
    has_gradient: bool,
) -> Option<BorderSides> {
    let border = computed.border();
    let side = |width: f32, color: Option<bevy_color::Color>| {
        if width < 0.5 {
            return None;
        }
        match color.and_then(cell_color) {
            Some(color) => Some(color),
            None if has_gradient => Some(CellColor::Reset),
            None => None,
        }
    };
    let sides = BorderSides {
        top: side(border.min_inset.y, colors.map(|colors| colors.top)),
        right: side(border.max_inset.x, colors.map(|colors| colors.right)),
        bottom: side(border.max_inset.y, colors.map(|colors| colors.bottom)),
        left: side(border.min_inset.x, colors.map(|colors| colors.left)),
    };
    [sides.top, sides.right, sides.bottom, sides.left]
        .iter()
        .any(Option::is_some)
        .then_some(sides)
}

fn text_run(world: &World, entity: Entity, content: CellBox) -> Option<TextRun> {
    let text = world.get::<ResolvedText>(entity)?;
    if content.is_empty() {
        return None;
    }
    Some(TextRun {
        text: text.clone(),
        content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_sits_one_below_the_widget_on_its_entity() {
        let mut world = World::new();
        let both = world.spawn((UiStackIndex(4), UiWidget::default())).id();
        let node = world.spawn(UiStackIndex(4)).id();
        assert_eq!(node_position(&world, both), 3);
        assert_eq!(node_position(&world, node), 4);
    }
}
