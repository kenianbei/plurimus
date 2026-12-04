//! Core's widget pipeline: widget entities extracted, then drawn in one
//! sorted pass.
//!
//! Every widget that reaches the ui pass is drawn here, sorted by
//! `(order, source entity)` so equal orders still resolve the same way from
//! one frame to the next, and rendered into its target camera's buffer. A
//! widget marked [`RasterDeferred`] opts out of this extraction because
//! another pipeline owns its drawing - that pipeline spawns its own
//! [`ExtractedWidget`], which is what keeps a deferred widget in the same
//! order as everything else, and a pipeline drawing over a widget spawns
//! one at a higher order.

use std::sync::Arc;

use bevy_ecs::prelude::{Commands, Component, Entity, Query, Res, Without};
use bevy_ecs::schedule::SystemSet;
use bevy_extract::{Extract, MainEntity, TemporaryEntity};

use super::placement::{ComputedUiCamera, Hidden, UiArea, UiStackIndex, resolve_area};
use super::{TerminalWidget, UiWidget};
use crate::TerminalRenderApp;
use crate::camera::{CameraBuffer, DefaultCamera, camera_buffer_mut};

/// Marks a widget whose extraction and rasterization another system owns;
/// core's own widget pipeline skips it. The owning pipeline spawns its own
/// [`ExtractedWidget`] so the widget still renders in order with the rest.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RasterDeferred;

/// The widget rasterizer's set within
/// [`RasterizeSystems::Ui`](crate::RasterizeSystems::Ui); pipelines that
/// draw beneath widgets order themselves before it.
#[derive(SystemSet, Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct WidgetRasterize;

/// Render-world copy of a widget entity, living for one frame's
/// [`TerminalRender`](crate::TerminalRender).
///
/// `target` is the main-world camera entity; rasterization resolves it
/// through the extracted camera's [`MainEntity`], because render-world
/// cameras spawn from deferred commands and do not exist yet during
/// extraction. Deferred-raster pipelines spawn their own during extraction.
#[derive(Component)]
#[require(TemporaryEntity<TerminalRenderApp>)]
#[non_exhaustive]
pub struct ExtractedWidget {
    /// What to render.
    pub widget: Arc<dyn TerminalWidget>,
    /// Camera-local placement.
    pub area: UiArea,
    /// Position in the draw order, a [`UiStackIndex`]; higher renders
    /// later, on top.
    pub order: u32,
    /// The main-world widget entity, tie-breaking equal orders.
    pub source: MainEntity,
    /// Main-world target camera; `None` falls back to the default camera.
    pub target: Option<MainEntity>,
}

impl ExtractedWidget {
    /// A widget extracted for `source`, on the default camera at order
    /// zero.
    #[must_use]
    pub fn new(widget: Arc<dyn TerminalWidget>, area: UiArea, source: Entity) -> Self {
        Self {
            widget,
            area,
            order: 0,
            source: MainEntity::from(source),
            target: None,
        }
    }

    /// Sets the position in the draw order; higher renders later, on top.
    #[must_use]
    pub const fn with_order(mut self, order: u32) -> Self {
        self.order = order;
        self
    }

    /// Sets the main-world camera to render on; `None` is the default
    /// camera.
    #[must_use]
    pub fn with_target(mut self, target: Option<Entity>) -> Self {
        self.target = target.map(MainEntity::from);
        self
    }
}

pub(crate) fn extract_widgets(
    widgets: Extract<
        Query<
            (Entity, &UiWidget, &UiArea, &UiStackIndex, &ComputedUiCamera),
            (Without<Hidden>, Without<RasterDeferred>),
        >,
    >,
    mut commands: Commands,
) {
    for (source, widget, area, order, camera) in &widgets {
        commands.spawn(ExtractedWidget {
            widget: widget.content(),
            area: *area,
            order: order.0,
            source: MainEntity::from(source),
            target: camera.0.map(MainEntity::from),
        });
    }
}

pub(crate) fn rasterize_widgets(
    widgets: Query<&ExtractedWidget>,
    default_camera: Res<DefaultCamera>,
    mut cameras: Query<(MainEntity, &mut CameraBuffer)>,
) {
    let mut ordered: Vec<&ExtractedWidget> = widgets.iter().collect();
    ordered.sort_by_key(|widget| (widget.order, widget.source));
    let fallback = default_camera.0.map(MainEntity::from);
    for extracted in ordered {
        let Some(target) = extracted.target.or(fallback) else {
            continue;
        };
        let Some(mut buffer) = camera_buffer_mut(&mut cameras, target) else {
            continue;
        };
        let area = resolve_area(extracted.area, buffer.0.area);
        if area.is_empty() {
            continue;
        }
        extracted.widget.render(area, &mut buffer.0);
    }
}
